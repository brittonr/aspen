//! Architecture-neutral portable Wasm actor snapshot model, digest, and fail-closed verification.

/// Canonical ISA-independent scalar global value stored in little-endian bit representation.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[octet::sealed_enum]
pub enum CanonicalGlobalValue {
    I32(i32),
    I64(i64),
    F32Bits(u32),
    F64Bits(u64),
}

impl CanonicalGlobalValue {
    pub(super) fn from_wasmtime_val(val: wasmtime::Val) -> Result<Self, super::WasmtimeHostError> {
        match val {
            wasmtime::Val::I32(v) => Ok(Self::I32(v)),
            wasmtime::Val::I64(v) => Ok(Self::I64(v)),
            wasmtime::Val::F32(bits) => Ok(Self::F32Bits(bits)),
            wasmtime::Val::F64(bits) => Ok(Self::F64Bits(bits)),
            other => Err(super::WasmtimeHostError::UnsupportedGlobalType(format!("{other:?}"))),
        }
    }

    pub(super) const fn to_wasmtime_val(self) -> wasmtime::Val {
        match self {
            Self::I32(v) => wasmtime::Val::I32(v),
            Self::I64(v) => wasmtime::Val::I64(v),
            Self::F32Bits(bits) => wasmtime::Val::F32(bits),
            Self::F64Bits(bits) => wasmtime::Val::F64(bits),
        }
    }

    pub(super) fn encode_le(&self, out: &mut impl Extend<u8>) {
        match self {
            Self::I32(v) => {
                out.extend([1]);
                out.extend(v.to_le_bytes());
            }
            Self::I64(v) => {
                out.extend([2]);
                out.extend(v.to_le_bytes());
            }
            Self::F32Bits(bits) => {
                out.extend([3]);
                out.extend(bits.to_le_bytes());
            }
            Self::F64Bits(bits) => {
                out.extend([4]);
                out.extend(bits.to_le_bytes());
            }
        }
    }

    pub(super) fn decode_le(cursor: &mut super::codec::WireCursor<'_>) -> Result<Self, super::WasmtimeHostError> {
        let tag = cursor.read_u8()?;
        match tag {
            1 => Ok(Self::I32(i32::from_le_bytes(cursor.read_array::<4>()?))),
            2 => Ok(Self::I64(i64::from_le_bytes(cursor.read_array::<8>()?))),
            3 => Ok(Self::F32Bits(u32::from_le_bytes(cursor.read_array::<4>()?))),
            4 => Ok(Self::F64Bits(u64::from_le_bytes(cursor.read_array::<8>()?))),
            other => Err(super::WasmtimeHostError::InvalidSnapshot(format!("unknown global value tag {other}"))),
        }
    }
}

/// Named exported Wasm global captured in canonical sorted order.
#[derive(Clone)]
#[derive(Debug)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct CanonicalGlobalEntry {
    pub name: String,
    pub mutable: bool,
    pub value: CanonicalGlobalValue,
}

/// Architecture-neutral portable Wasm actor state snapshot (`x86_64-linux <-> aarch64-linux`).
///
/// Serializes linear memory, canonical scalar globals, and idempotency metadata in
/// deterministic little-endian form sealed by BLAKE3 digests verified fail-closed before restore.
#[derive(Clone)]
#[derive(Debug)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct PortableActorSnapshotV1 {
    pub schema: String,
    pub actor_id: String,
    pub source_arch: super::PortableArch,
    pub module_blake3: String,
    pub linear_memory_pages: u32,
    pub linear_memory: Vec<u8>,
    pub linear_memory_blake3: String,
    pub globals_canonical: Vec<CanonicalGlobalEntry>,
    pub committed_seq: u64,
    pub idempotency_keys: std::collections::BTreeSet<String>,
    pub snapshot_digest: String,
}

impl PortableActorSnapshotV1 {
    /// Computes the canonical little-endian domain-separated BLAKE3 digest of all snapshot fields.
    pub fn compute_digest(&self) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"molten.wasm.portable-actor-snapshot.v1\0");
        hash_len_prefixed(&mut hasher, self.schema.as_bytes());
        hash_len_prefixed(&mut hasher, self.actor_id.as_bytes());
        hash_len_prefixed(&mut hasher, self.source_arch.as_str().as_bytes());
        hash_len_prefixed(&mut hasher, self.module_blake3.as_bytes());
        hasher.update(&self.linear_memory_pages.to_le_bytes());
        hash_len_prefixed(&mut hasher, self.linear_memory_blake3.as_bytes());
        hasher.update(&(self.globals_canonical.len() as u64).to_le_bytes());
        let mut val_buf = Vec::with_capacity(9);
        for global in &self.globals_canonical {
            hash_len_prefixed(&mut hasher, global.name.as_bytes());
            hasher.update(&[u8::from(global.mutable)]);
            val_buf.clear();
            global.value.encode_le(&mut val_buf);
            hasher.update(&val_buf);
        }
        hasher.update(&self.committed_seq.to_le_bytes());
        hasher.update(&(self.idempotency_keys.len() as u64).to_le_bytes());
        for key in &self.idempotency_keys {
            hash_len_prefixed(&mut hasher, key.as_bytes());
        }
        let digest = format!("blake3:{}", hasher.finalize().to_hex());
        debug_assert!(is_valid_blake3_ref(&digest));
        debug_assert_eq!(digest.len(), 71);
        digest
    }

    /// Verifies schema, memory page bounds, `module_blake3` parity, `linear_memory_blake3`,
    /// canonical global ordering, and `snapshot_digest` fail-closed.
    pub fn verify(
        &self,
        expected_module_blake3: Option<&str>,
        max_memory_pages: u32,
    ) -> Result<(), super::WasmtimeHostError> {
        if self.schema != super::PORTABLE_SNAPSHOT_SCHEMA_V1 {
            return Err(super::WasmtimeHostError::InvalidSnapshot(format!(
                "unsupported snapshot schema '{}'",
                self.schema
            )));
        }
        if self.actor_id.is_empty() {
            return Err(super::WasmtimeHostError::InvalidSnapshot("empty actor_id".into()));
        }
        if !is_valid_blake3_ref(&self.module_blake3) {
            return Err(super::WasmtimeHostError::InvalidSnapshot("invalid module_blake3 digest format".into()));
        }
        if !is_valid_blake3_ref(&self.linear_memory_blake3) {
            return Err(super::WasmtimeHostError::InvalidSnapshot("invalid linear_memory_blake3 digest format".into()));
        }
        if !is_valid_blake3_ref(&self.snapshot_digest) {
            return Err(super::WasmtimeHostError::InvalidSnapshot("invalid snapshot_digest format".into()));
        }
        if let Some(expected) = expected_module_blake3
            && self.module_blake3 != expected
        {
            return Err(super::WasmtimeHostError::ModuleDigestMismatch {
                expected: expected.to_string(),
                actual: self.module_blake3.clone(),
            });
        }
        self.verify_linear_memory(max_memory_pages)?;
        if self.globals_canonical.len() > super::MAX_PORTABLE_GLOBALS {
            return Err(super::WasmtimeHostError::InvalidSnapshot(format!(
                "globals_canonical length {} exceeds limit {}",
                self.globals_canonical.len(),
                super::MAX_PORTABLE_GLOBALS
            )));
        }
        if self.idempotency_keys.len() > super::MAX_PORTABLE_IDEMPOTENCY_KEYS {
            return Err(super::WasmtimeHostError::InvalidSnapshot(format!(
                "idempotency_keys length {} exceeds limit {}",
                self.idempotency_keys.len(),
                super::MAX_PORTABLE_IDEMPOTENCY_KEYS
            )));
        }
        for pair in self.globals_canonical.windows(2) {
            if pair[0].name >= pair[1].name {
                return Err(super::WasmtimeHostError::InvalidSnapshot(
                    "globals_canonical must be strictly sorted with unique names".into(),
                ));
            }
        }
        let computed_digest = self.compute_digest();
        if computed_digest != self.snapshot_digest {
            return Err(super::WasmtimeHostError::SnapshotDigestMismatch {
                expected: self.snapshot_digest.clone(),
                actual: computed_digest,
            });
        }
        debug_assert_eq!(computed_digest, self.snapshot_digest);
        debug_assert_eq!(self.schema, super::PORTABLE_SNAPSHOT_SCHEMA_V1);
        Ok(())
    }

    fn verify_linear_memory(&self, max_memory_pages: u32) -> Result<(), super::WasmtimeHostError> {
        let capped_pages = max_memory_pages.min(super::MAX_PORTABLE_MEMORY_PAGES);
        if self.linear_memory_pages == 0 || self.linear_memory_pages > capped_pages {
            return Err(super::WasmtimeHostError::MemoryPagesExceeded {
                observed: self.linear_memory_pages,
                max_pages: capped_pages,
            });
        }
        let expected_len = usize::try_from(self.linear_memory_pages)
            .ok()
            .and_then(|pages| pages.checked_mul(super::WASM_PAGE_SIZE_BYTES))
            .ok_or_else(|| super::WasmtimeHostError::InvalidSnapshot("linear memory length overflow".into()))?;
        if self.linear_memory.len() != expected_len {
            return Err(super::WasmtimeHostError::InvalidSnapshot(format!(
                "linear memory length {} != expected {} ({} pages)",
                self.linear_memory.len(),
                expected_len,
                self.linear_memory_pages
            )));
        }
        let computed_mem_ref = molten_preserves_shell::content_ref_from_bytes(&self.linear_memory);
        if computed_mem_ref != self.linear_memory_blake3 {
            return Err(super::WasmtimeHostError::LinearMemoryDigestMismatch {
                expected: self.linear_memory_blake3.clone(),
                actual: computed_mem_ref,
            });
        }
        debug_assert_eq!(self.linear_memory.len(), expected_len);
        debug_assert_eq!(computed_mem_ref, self.linear_memory_blake3);
        Ok(())
    }
}

pub(super) fn is_valid_blake3_ref(digest: &str) -> bool {
    let Some(hex) = digest.strip_prefix("blake3:") else {
        return false;
    };
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hash_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}
