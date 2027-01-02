//! Architecture-neutral portable Wasm actor snapshots for cross-ISA live migration.

/// Canonical schema identifier for architecture-neutral portable Wasm actor snapshots.
pub const PORTABLE_SNAPSHOT_SCHEMA_V1: &str = "molten.wasm.portable-actor-snapshot.v1";
/// Standard Wasm linear memory page size (64 KiB).
pub const WASM_PAGE_SIZE_BYTES: usize = 65_536;
/// Hard ceiling on linear memory pages accepted during portable cross-ISA migration.
pub const MAX_PORTABLE_MEMORY_PAGES: u32 = 256;

/// Canonical ISA-independent Wasm scalar global value in little-endian bit representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PortableGlobalValue {
    I32(i32),
    I64(i64),
    F32Bits(u32),
    F64Bits(u64),
}

impl PortableGlobalValue {
    fn encode_le(self) -> ([u8; 9], usize) {
        let mut buf = [0u8; 9];
        let len = match self {
            Self::I32(v) => {
                buf[0] = 1;
                buf[1..5].copy_from_slice(&v.to_le_bytes());
                5
            }
            Self::I64(v) => {
                buf[0] = 2;
                buf[1..9].copy_from_slice(&v.to_le_bytes());
                9
            }
            Self::F32Bits(bits) => {
                buf[0] = 3;
                buf[1..5].copy_from_slice(&bits.to_le_bytes());
                5
            }
            Self::F64Bits(bits) => {
                buf[0] = 4;
                buf[1..9].copy_from_slice(&bits.to_le_bytes());
                9
            }
        };
        debug_assert!(matches!(buf[0], 1..=4));
        debug_assert!(len == 5 || len == 9);
        (buf, len)
    }
}

/// Named exported Wasm global captured in canonical sorted order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortableGlobalEntry {
    pub name: String,
    pub mutable: bool,
    pub value: PortableGlobalValue,
}

/// Architecture-neutral portable Wasm actor snapshot verified fail-closed during cross-ISA
/// live migration (`x86_64-linux <-> aarch64-linux`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortableActorSnapshotV1 {
    pub schema: String,
    pub actor_id: String,
    pub source_arch: super::types::NodeArch,
    pub module_blake3: String,
    pub linear_memory_pages: u32,
    pub linear_memory: Vec<u8>,
    pub linear_memory_blake3: String,
    pub globals_canonical: Vec<PortableGlobalEntry>,
    pub committed_seq: u64,
    pub idempotency_keys: std::collections::BTreeSet<String>,
    pub snapshot_digest: String,
}

/// Inputs required to construct and seal a canonical [`PortableActorSnapshotV1`].
#[derive(Debug, Clone)]
pub struct ActorSnapshotSealInput {
    pub actor_id: String,
    pub source_arch: super::types::NodeArch,
    pub module_blake3: String,
    pub linear_memory_pages: u32,
    pub linear_memory: Vec<u8>,
    pub globals_canonical: Vec<PortableGlobalEntry>,
    pub committed_seq: u64,
    pub idempotency_keys: std::collections::BTreeSet<String>,
}

impl PortableActorSnapshotV1 {
    /// Constructs and cryptographically seals a canonical [`PortableActorSnapshotV1`].
    pub fn seal(input: ActorSnapshotSealInput) -> Result<Self, super::fault::ClusterRouterError> {
        let ActorSnapshotSealInput {
            actor_id,
            source_arch,
            module_blake3,
            linear_memory_pages,
            linear_memory,
            mut globals_canonical,
            committed_seq,
            idempotency_keys,
        } = input;
        let expected_len = usize::try_from(linear_memory_pages)
            .ok()
            .and_then(|pages| pages.checked_mul(WASM_PAGE_SIZE_BYTES))
            .ok_or_else(|| super::fault::ClusterRouterError::PortableSnapshotInvalid {
                actor_id: actor_id.clone(),
                reason: "linear memory length overflow".into(),
            })?;
        if linear_memory_pages == 0
            || linear_memory_pages > MAX_PORTABLE_MEMORY_PAGES
            || linear_memory.len() != expected_len
        {
            return Err(super::fault::ClusterRouterError::PortableSnapshotInvalid {
                actor_id,
                reason: format!(
                    "linear memory size {} does not match {} pages",
                    linear_memory.len(),
                    linear_memory_pages
                ),
            });
        }
        globals_canonical.sort_by(|a, b| a.name.cmp(&b.name));
        let linear_memory_blake3 = super::digest::blake3_ref(&linear_memory);
        let mut snap = Self {
            schema: PORTABLE_SNAPSHOT_SCHEMA_V1.to_string(),
            actor_id,
            source_arch,
            module_blake3,
            linear_memory_pages,
            linear_memory,
            linear_memory_blake3,
            globals_canonical,
            committed_seq,
            idempotency_keys,
            snapshot_digest: String::new(),
        };
        snap.snapshot_digest = snap.compute_digest();
        snap.verify(&snap.actor_id, None, Some(source_arch))?;
        debug_assert_eq!(snap.linear_memory.len(), expected_len);
        debug_assert!(super::digest::is_valid_blake3_ref(&snap.snapshot_digest));
        Ok(snap)
    }

    /// Computes the canonical little-endian domain-separated BLAKE3 digest matching
    /// `molten_spacewasm::wasmtime_host::PortableActorSnapshotV1::compute_digest`.
    pub fn compute_digest(&self) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"molten.wasm.portable-actor-snapshot.v1\0");
        super::digest::hash_len_prefixed(&mut hasher, self.schema.as_bytes());
        super::digest::hash_len_prefixed(&mut hasher, self.actor_id.as_bytes());
        super::digest::hash_len_prefixed(&mut hasher, self.source_arch.as_str().as_bytes());
        super::digest::hash_len_prefixed(&mut hasher, self.module_blake3.as_bytes());
        hasher.update(&self.linear_memory_pages.to_le_bytes());
        super::digest::hash_len_prefixed(&mut hasher, self.linear_memory_blake3.as_bytes());
        hasher.update(&(self.globals_canonical.len() as u64).to_le_bytes());
        for global in &self.globals_canonical {
            super::digest::hash_len_prefixed(&mut hasher, global.name.as_bytes());
            hasher.update(&[u8::from(global.mutable)]);
            let (val_buf, val_len) = global.value.encode_le();
            hasher.update(&val_buf[..val_len]);
        }
        hasher.update(&self.committed_seq.to_le_bytes());
        hasher.update(&(self.idempotency_keys.len() as u64).to_le_bytes());
        for key in &self.idempotency_keys {
            super::digest::hash_len_prefixed(&mut hasher, key.as_bytes());
        }
        let digest = format!("blake3:{}", hasher.finalize().to_hex());
        debug_assert!(super::digest::is_valid_blake3_ref(&digest));
        debug_assert!(!self.schema.is_empty());
        digest
    }

    /// Verifies snapshot schema, actor identity, architecture, module parity, linear memory
    /// BLAKE3 digest, canonical global ordering, and `snapshot_digest` fail-closed.
    pub fn verify(
        &self,
        expected_actor_id: &str,
        expected_module_blake3: Option<&str>,
        expected_source_arch: Option<super::types::NodeArch>,
    ) -> Result<(), super::fault::ClusterRouterError> {
        self.verify_header(expected_actor_id, expected_module_blake3, expected_source_arch)?;
        self.verify_memory_and_digest(expected_actor_id)
    }

    fn verify_header(
        &self,
        expected_actor_id: &str,
        expected_module_blake3: Option<&str>,
        expected_source_arch: Option<super::types::NodeArch>,
    ) -> Result<(), super::fault::ClusterRouterError> {
        if self.schema != PORTABLE_SNAPSHOT_SCHEMA_V1 {
            return Err(invalid_snapshot(expected_actor_id, format!("unsupported snapshot schema '{}'", self.schema)));
        }
        if self.actor_id != expected_actor_id {
            return Err(invalid_snapshot(
                expected_actor_id,
                format!("snapshot actor_id '{}' != expected '{}'", self.actor_id, expected_actor_id),
            ));
        }
        if let Some(expected_arch) = expected_source_arch
            && self.source_arch != expected_arch
        {
            return Err(invalid_snapshot(
                expected_actor_id,
                format!(
                    "snapshot source_arch '{}' != source node arch '{}'",
                    self.source_arch.as_str(),
                    expected_arch.as_str()
                ),
            ));
        }
        if !super::digest::is_valid_blake3_ref(&self.module_blake3) {
            return Err(invalid_snapshot(expected_actor_id, "invalid module_blake3 digest format"));
        }
        if !super::digest::is_valid_blake3_ref(&self.linear_memory_blake3) {
            return Err(invalid_snapshot(expected_actor_id, "invalid linear_memory_blake3 digest format"));
        }
        if !super::digest::is_valid_blake3_ref(&self.snapshot_digest) {
            return Err(invalid_snapshot(expected_actor_id, "invalid snapshot_digest format"));
        }
        if let Some(expected_mod) = expected_module_blake3
            && self.module_blake3 != expected_mod
        {
            return Err(super::fault::ClusterRouterError::ModuleDigestMismatch {
                actor_id: expected_actor_id.to_string(),
                expected: expected_mod.to_string(),
                actual: self.module_blake3.clone(),
            });
        }
        debug_assert_eq!(self.schema, PORTABLE_SNAPSHOT_SCHEMA_V1);
        debug_assert_eq!(self.actor_id, expected_actor_id);
        Ok(())
    }

    fn verify_memory_and_digest(&self, expected_actor_id: &str) -> Result<(), super::fault::ClusterRouterError> {
        if self.linear_memory_pages == 0 || self.linear_memory_pages > MAX_PORTABLE_MEMORY_PAGES {
            return Err(invalid_snapshot(
                expected_actor_id,
                format!(
                    "linear_memory_pages {} out of bounds 1..={MAX_PORTABLE_MEMORY_PAGES}",
                    self.linear_memory_pages
                ),
            ));
        }
        let expected_len = usize::try_from(self.linear_memory_pages)
            .ok()
            .and_then(|pages| pages.checked_mul(WASM_PAGE_SIZE_BYTES))
            .ok_or_else(|| invalid_snapshot(expected_actor_id, "linear memory size overflow"))?;
        if self.linear_memory.len() != expected_len {
            return Err(invalid_snapshot(
                expected_actor_id,
                format!("linear memory length {} != expected {expected_len}", self.linear_memory.len()),
            ));
        }
        let observed_mem_digest = super::digest::blake3_ref(&self.linear_memory);
        if observed_mem_digest != self.linear_memory_blake3 {
            return Err(invalid_snapshot(
                expected_actor_id,
                format!(
                    "linear_memory_blake3 mismatch: expected {}, observed {observed_mem_digest}",
                    self.linear_memory_blake3
                ),
            ));
        }
        for pair in self.globals_canonical.windows(2) {
            if pair[0].name >= pair[1].name {
                return Err(invalid_snapshot(
                    expected_actor_id,
                    "globals_canonical must be strictly sorted with unique names",
                ));
            }
        }
        let observed_digest = self.compute_digest();
        if observed_digest != self.snapshot_digest {
            return Err(invalid_snapshot(
                expected_actor_id,
                format!("snapshot_digest mismatch: expected {}, observed {observed_digest}", self.snapshot_digest),
            ));
        }
        debug_assert_eq!(observed_mem_digest, self.linear_memory_blake3);
        debug_assert_eq!(observed_digest, self.snapshot_digest);
        Ok(())
    }
}

fn invalid_snapshot(actor_id: &str, reason: impl Into<String>) -> super::fault::ClusterRouterError {
    super::fault::ClusterRouterError::PortableSnapshotInvalid {
        actor_id: actor_id.to_string(),
        reason: reason.into(),
    }
}
