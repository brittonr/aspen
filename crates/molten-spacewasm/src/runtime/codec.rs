//! Canonical little-endian binary wire codec for [`PortableActorSnapshotV1`].

/// Minimum wire bytes required to encode a single canonical global entry
/// (4-byte name length + 1-byte mutability + 1-byte value tag + 4-byte scalar payload).
const MIN_WIRE_GLOBAL_BYTES: usize = 10;
/// Minimum wire bytes required to encode a single length-prefixed idempotency key.
const MIN_WIRE_KEY_BYTES: usize = 4;
/// Binary wire magic header for canonical little-endian [`PortableActorSnapshotV1`] encoding.
pub(super) const SNAPSHOT_WIRE_MAGIC: &[u8; 8] = b"MLTNPS01";

impl super::PortableActorSnapshotV1 {
    /// Serializes the snapshot into a canonical ISA-independent little-endian byte vector.
    pub fn to_canonical_bytes(&self) -> Result<Vec<u8>, super::WasmtimeHostError> {
        self.verify(None, super::MAX_PORTABLE_MEMORY_PAGES)?;
        let mut out = Vec::with_capacity(self.linear_memory.len().saturating_add(512));
        out.extend_from_slice(SNAPSHOT_WIRE_MAGIC);
        write_len_str(&mut out, &self.schema)?;
        write_len_str(&mut out, &self.actor_id)?;
        out.push(self.source_arch.tag_byte());
        write_len_str(&mut out, &self.module_blake3)?;
        out.extend_from_slice(&self.linear_memory_pages.to_le_bytes());
        write_len_bytes(&mut out, &self.linear_memory)?;
        write_len_str(&mut out, &self.linear_memory_blake3)?;
        let globals_len = u32::try_from(self.globals_canonical.len())
            .map_err(|_| super::WasmtimeHostError::InvalidSnapshot("too many globals".into()))?;
        out.extend_from_slice(&globals_len.to_le_bytes());
        for global in &self.globals_canonical {
            write_len_str(&mut out, &global.name)?;
            out.push(u8::from(global.mutable));
            global.value.encode_le(&mut out);
        }
        out.extend_from_slice(&self.committed_seq.to_le_bytes());
        let keys_len = u32::try_from(self.idempotency_keys.len())
            .map_err(|_| super::WasmtimeHostError::InvalidSnapshot("too many idempotency keys".into()))?;
        out.extend_from_slice(&keys_len.to_le_bytes());
        for key in &self.idempotency_keys {
            write_len_str(&mut out, key)?;
        }
        write_len_str(&mut out, &self.snapshot_digest)?;
        debug_assert!(out.starts_with(SNAPSHOT_WIRE_MAGIC));
        debug_assert!(out.len() > self.linear_memory.len());
        Ok(out)
    }

    /// Decodes a canonical little-endian byte buffer and verifies all integrity digests
    /// fail-closed.
    pub fn from_canonical_bytes(bytes: &[u8], max_memory_pages: u32) -> Result<Self, super::WasmtimeHostError> {
        let mut cursor = WireCursor::new(bytes);
        let magic = cursor.read_array::<8>()?;
        if &magic != SNAPSHOT_WIRE_MAGIC {
            return Err(super::WasmtimeHostError::InvalidSnapshot("invalid portable snapshot magic header".into()));
        }
        let schema = cursor.read_string()?;
        let actor_id = cursor.read_string()?;
        let source_arch = super::PortableArch::from_tag_byte(cursor.read_u8()?)?;
        let module_blake3 = cursor.read_string()?;
        let (linear_memory_pages, linear_memory) = decode_linear_memory(&mut cursor, max_memory_pages)?;
        let linear_memory_blake3 = cursor.read_string()?;
        let globals_canonical = decode_globals(&mut cursor)?;
        let committed_seq = cursor.read_u64()?;
        let idempotency_keys = decode_idempotency_keys(&mut cursor)?;
        let snapshot_digest = cursor.read_string()?;
        if !cursor.is_eof() {
            return Err(super::WasmtimeHostError::InvalidSnapshot(
                "trailing bytes after portable snapshot payload".into(),
            ));
        }
        let snapshot = Self {
            schema,
            actor_id,
            source_arch,
            module_blake3,
            linear_memory_pages,
            linear_memory,
            linear_memory_blake3,
            globals_canonical,
            committed_seq,
            idempotency_keys,
            snapshot_digest,
        };
        snapshot.verify(None, max_memory_pages)?;
        debug_assert!(cursor.is_eof());
        debug_assert_eq!(snapshot.schema, super::PORTABLE_SNAPSHOT_SCHEMA_V1);
        Ok(snapshot)
    }
}

fn decode_linear_memory(
    cursor: &mut WireCursor<'_>,
    max_memory_pages: u32,
) -> Result<(u32, Vec<u8>), super::WasmtimeHostError> {
    let linear_memory_pages = cursor.read_u32()?;
    let capped_pages = max_memory_pages.min(super::MAX_PORTABLE_MEMORY_PAGES);
    if linear_memory_pages == 0 || linear_memory_pages > capped_pages {
        return Err(super::WasmtimeHostError::MemoryPagesExceeded {
            observed: linear_memory_pages,
            max_pages: capped_pages,
        });
    }
    let expected_mem_len = usize::try_from(linear_memory_pages)
        .ok()
        .and_then(|pages| pages.checked_mul(super::WASM_PAGE_SIZE_BYTES))
        .ok_or_else(|| super::WasmtimeHostError::InvalidSnapshot("linear memory length overflow".into()))?;
    let declared_mem_len = usize::try_from(cursor.read_u32()?)
        .map_err(|_| super::WasmtimeHostError::InvalidSnapshot("declared linear memory length overflow".into()))?;
    if declared_mem_len != expected_mem_len {
        return Err(super::WasmtimeHostError::InvalidSnapshot(format!(
            "declared linear memory length {declared_mem_len} != expected {expected_mem_len} ({linear_memory_pages} pages)"
        )));
    }
    let linear_memory = cursor.read_slice(declared_mem_len)?.to_vec();
    debug_assert_eq!(linear_memory.len(), expected_mem_len);
    debug_assert!(linear_memory_pages > 0 && linear_memory_pages <= capped_pages);
    Ok((linear_memory_pages, linear_memory))
}

fn decode_globals(cursor: &mut WireCursor<'_>) -> Result<Vec<super::CanonicalGlobalEntry>, super::WasmtimeHostError> {
    let globals_len = usize::try_from(cursor.read_u32()?)
        .map_err(|_| super::WasmtimeHostError::InvalidSnapshot("declared globals count overflow".into()))?;
    if globals_len > super::MAX_PORTABLE_GLOBALS || globals_len > cursor.remaining() / MIN_WIRE_GLOBAL_BYTES {
        return Err(super::WasmtimeHostError::InvalidSnapshot(format!(
            "declared globals count {globals_len} exceeds wire/ceiling bounds"
        )));
    }
    let mut globals_canonical = Vec::new();
    globals_canonical
        .try_reserve_exact(globals_len)
        .map_err(|_| super::WasmtimeHostError::InvalidSnapshot("globals allocation exceeded".into()))?;
    for _ in 0..globals_len {
        let name = cursor.read_string()?;
        let is_mutable = match cursor.read_u8()? {
            0 => false,
            1 => true,
            other => {
                return Err(super::WasmtimeHostError::InvalidSnapshot(format!(
                    "invalid global mutability byte {other}"
                )));
            }
        };
        let value = super::CanonicalGlobalValue::decode_le(cursor)?;
        if globals_canonical.len() >= super::MAX_PORTABLE_GLOBALS {
            return Err(super::WasmtimeHostError::InvalidSnapshot(format!(
                "decoded globals count exceeds ceiling {}",
                super::MAX_PORTABLE_GLOBALS
            )));
        }
        globals_canonical.push(super::CanonicalGlobalEntry {
            name,
            mutable: is_mutable,
            value,
        });
    }
    debug_assert_eq!(globals_canonical.len(), globals_len);
    debug_assert!(globals_canonical.len() <= super::MAX_PORTABLE_GLOBALS);
    Ok(globals_canonical)
}

fn decode_idempotency_keys(
    cursor: &mut WireCursor<'_>,
) -> Result<std::collections::BTreeSet<String>, super::WasmtimeHostError> {
    let keys_len = usize::try_from(cursor.read_u32()?)
        .map_err(|_| super::WasmtimeHostError::InvalidSnapshot("declared idempotency keys count overflow".into()))?;
    if keys_len > super::MAX_PORTABLE_IDEMPOTENCY_KEYS || keys_len > cursor.remaining() / MIN_WIRE_KEY_BYTES {
        return Err(super::WasmtimeHostError::InvalidSnapshot(format!(
            "declared idempotency keys count {keys_len} exceeds wire/ceiling bounds"
        )));
    }
    let mut idempotency_keys = std::collections::BTreeSet::new();
    let mut prev_key: Option<String> = None;
    for _ in 0..keys_len {
        let key = cursor.read_string()?;
        if let Some(prev) = &prev_key
            && prev >= &key
        {
            return Err(super::WasmtimeHostError::InvalidSnapshot(
                "idempotency_keys must be strictly sorted and unique on the wire".into(),
            ));
        }
        prev_key = Some(key.clone());
        idempotency_keys.insert(key);
    }
    debug_assert_eq!(idempotency_keys.len(), keys_len);
    debug_assert!(idempotency_keys.len() <= super::MAX_PORTABLE_IDEMPOTENCY_KEYS);
    Ok(idempotency_keys)
}

pub(super) fn write_len_bytes(out: &mut impl Extend<u8>, bytes: &[u8]) -> Result<(), super::WasmtimeHostError> {
    let len = u32::try_from(bytes.len())
        .map_err(|_| super::WasmtimeHostError::InvalidSnapshot("field length exceeds u32".into()))?;
    out.extend(len.to_le_bytes());
    out.extend(bytes.iter().copied());
    Ok(())
}

pub(super) fn write_len_str(out: &mut impl Extend<u8>, text: &str) -> Result<(), super::WasmtimeHostError> {
    write_len_bytes(out, text.as_bytes())
}

pub(super) struct WireCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> WireCursor<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    const fn is_eof(&self) -> bool {
        self.pos == self.bytes.len()
    }

    const fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], super::WasmtimeHostError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| super::WasmtimeHostError::InvalidSnapshot("wire cursor overflow".into()))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| super::WasmtimeHostError::InvalidSnapshot("truncated portable snapshot bytes".into()))?;
        self.pos = end;
        Ok(slice)
    }

    pub(super) fn read_array<const N: usize>(&mut self) -> Result<[u8; N], super::WasmtimeHostError> {
        let slice = self.read_slice(N)?;
        let mut arr = [0u8; N];
        arr.copy_from_slice(slice);
        Ok(arr)
    }

    pub(super) fn read_u8(&mut self) -> Result<u8, super::WasmtimeHostError> {
        Ok(self.read_array::<1>()?[0])
    }

    fn read_u32(&mut self) -> Result<u32, super::WasmtimeHostError> {
        Ok(u32::from_le_bytes(self.read_array::<4>()?))
    }

    fn read_u64(&mut self) -> Result<u64, super::WasmtimeHostError> {
        Ok(u64::from_le_bytes(self.read_array::<8>()?))
    }

    fn read_bytes(&mut self) -> Result<Vec<u8>, super::WasmtimeHostError> {
        let len = usize::try_from(self.read_u32()?)
            .map_err(|_| super::WasmtimeHostError::InvalidSnapshot("wire byte length overflow".into()))?;
        Ok(self.read_slice(len)?.to_vec())
    }

    fn read_string(&mut self) -> Result<String, super::WasmtimeHostError> {
        let raw = self.read_bytes()?;
        String::from_utf8(raw)
            .map_err(|_| super::WasmtimeHostError::InvalidSnapshot("non-utf8 string in snapshot".into()))
    }
}
