//! Wasmtime 49 typed WIT effect host (`molten.wasm.component.effects.v1`) and
//! architecture-neutral [`PortableActorSnapshotV1`] capture/restore for cross-ISA
//! (`x86_64-linux <-> aarch64-linux`) live actor mobility.

use std::collections::BTreeSet;
use std::fmt;

use crate::guest_sdk::EFFECT_HOSTCALL_NAME;
use crate::guest_sdk::EFFECT_PROFILE_ID;
use crate::guest_sdk::EffectAuditReceipt;
use crate::guest_sdk::EffectBackend;
use crate::guest_sdk::EffectBudget;
use crate::guest_sdk::EffectCapability;
use crate::guest_sdk::EffectDispatchError;
use crate::guest_sdk::TypedEffectDispatcher;

/// Canonical schema identifier for architecture-neutral portable Wasm actor snapshots.
pub const PORTABLE_SNAPSHOT_SCHEMA_V1: &str = "molten.wasm.portable-actor-snapshot.v1";
/// Wasm import module namespace for typed WIT effect requests.
pub const WASMTIME_EFFECT_IMPORT_MODULE: &str = "molten:effects";
/// Legacy SpaceWasm/Molten hostcall import module namespace also bridged to
/// [`TypedEffectDispatcher`].
pub const WASMTIME_HOSTCALL_IMPORT_MODULE: &str = "molten:hostcall";
/// Canonical Wasm linear memory page size in bytes (64 KiB).
pub const WASM_PAGE_SIZE_BYTES: usize = 65_536;
/// Hard ceiling on portable linear memory pages accepted during snapshot capture/restore.
pub const MAX_PORTABLE_MEMORY_PAGES: u32 = 256;
/// Hard ceiling on exported globals accepted in a portable actor snapshot.
pub const MAX_PORTABLE_GLOBALS: usize = 4_096;
/// Hard ceiling on idempotency keys accepted in a portable actor snapshot.
pub const MAX_PORTABLE_IDEMPOTENCY_KEYS: usize = 65_536;
/// Minimum wire bytes required to encode a single canonical global entry
/// (4-byte name length + 1-byte mutability + 1-byte value tag + 4-byte scalar payload).
const MIN_WIRE_GLOBAL_BYTES: usize = 10;
/// Minimum wire bytes required to encode a single length-prefixed idempotency key.
const MIN_WIRE_KEY_BYTES: usize = 4;
/// Default response buffer offset used by the 2-argument `molten:hostcall::effect-request` import.
const HOSTCALL_RESPONSE_OFFSET: usize = 4096;
/// Binary wire magic header for canonical little-endian [`PortableActorSnapshotV1`] encoding.
const SNAPSHOT_WIRE_MAGIC: &[u8; 8] = b"MLTNPS01";

/// Target host architecture for cross-ISA actor mobility metadata.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
pub enum PortableArch {
    #[serde(rename = "x86_64-linux")]
    X86_64Linux,
    #[serde(rename = "aarch64-linux")]
    Aarch64Linux,
    #[serde(rename = "aarch64-darwin")]
    Aarch64Darwin,
}

impl PortableArch {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X86_64Linux => "x86_64-linux",
            Self::Aarch64Linux => "aarch64-linux",
            Self::Aarch64Darwin => "aarch64-darwin",
        }
    }

    pub const fn tag_byte(self) -> u8 {
        match self {
            Self::X86_64Linux => 1,
            Self::Aarch64Linux => 2,
            Self::Aarch64Darwin => 3,
        }
    }

    pub fn from_tag_byte(tag: u8) -> Result<Self, WasmtimeHostError> {
        match tag {
            1 => Ok(Self::X86_64Linux),
            2 => Ok(Self::Aarch64Linux),
            3 => Ok(Self::Aarch64Darwin),
            other => Err(WasmtimeHostError::InvalidSnapshot(format!("unknown arch tag byte {other}"))),
        }
    }

    pub fn from_str_strict(value: &str) -> Result<Self, WasmtimeHostError> {
        match value {
            "x86_64-linux" => Ok(Self::X86_64Linux),
            "aarch64-linux" => Ok(Self::Aarch64Linux),
            "aarch64-darwin" => Ok(Self::Aarch64Darwin),
            other => Err(WasmtimeHostError::InvalidSnapshot(format!("unsupported arch '{other}'"))),
        }
    }

    /// Returns the compile-time architecture tag of the current host process.
    pub const fn current_host() -> Self {
        #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
        {
            Self::Aarch64Darwin
        }
        #[cfg(all(target_arch = "aarch64", not(target_os = "macos")))]
        {
            Self::Aarch64Linux
        }
        #[cfg(not(target_arch = "aarch64"))]
        {
            Self::X86_64Linux
        }
    }
}

impl fmt::Display for PortableArch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Canonical ISA-independent scalar global value stored in little-endian bit representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CanonicalGlobalValue {
    I32(i32),
    I64(i64),
    F32Bits(u32),
    F64Bits(u64),
}

impl CanonicalGlobalValue {
    fn from_wasmtime_val(val: wasmtime::Val) -> Result<Self, WasmtimeHostError> {
        match val {
            wasmtime::Val::I32(v) => Ok(Self::I32(v)),
            wasmtime::Val::I64(v) => Ok(Self::I64(v)),
            wasmtime::Val::F32(bits) => Ok(Self::F32Bits(bits)),
            wasmtime::Val::F64(bits) => Ok(Self::F64Bits(bits)),
            other => Err(WasmtimeHostError::UnsupportedGlobalType(format!("{other:?}"))),
        }
    }

    const fn to_wasmtime_val(self) -> wasmtime::Val {
        match self {
            Self::I32(v) => wasmtime::Val::I32(v),
            Self::I64(v) => wasmtime::Val::I64(v),
            Self::F32Bits(bits) => wasmtime::Val::F32(bits),
            Self::F64Bits(bits) => wasmtime::Val::F64(bits),
        }
    }

    fn encode_le(&self, out: &mut Vec<u8>) {
        match self {
            Self::I32(v) => {
                out.push(1);
                out.extend_from_slice(&v.to_le_bytes());
            }
            Self::I64(v) => {
                out.push(2);
                out.extend_from_slice(&v.to_le_bytes());
            }
            Self::F32Bits(bits) => {
                out.push(3);
                out.extend_from_slice(&bits.to_le_bytes());
            }
            Self::F64Bits(bits) => {
                out.push(4);
                out.extend_from_slice(&bits.to_le_bytes());
            }
        }
    }

    fn decode_le(cursor: &mut WireCursor<'_>) -> Result<Self, WasmtimeHostError> {
        let tag = cursor.read_u8()?;
        match tag {
            1 => Ok(Self::I32(i32::from_le_bytes(cursor.read_array::<4>()?))),
            2 => Ok(Self::I64(i64::from_le_bytes(cursor.read_array::<8>()?))),
            3 => Ok(Self::F32Bits(u32::from_le_bytes(cursor.read_array::<4>()?))),
            4 => Ok(Self::F64Bits(u64::from_le_bytes(cursor.read_array::<8>()?))),
            other => Err(WasmtimeHostError::InvalidSnapshot(format!("unknown global value tag {other}"))),
        }
    }
}

/// Named exported Wasm global captured in canonical sorted order.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CanonicalGlobalEntry {
    pub name: String,
    pub mutable: bool,
    pub value: CanonicalGlobalValue,
}

/// Architecture-neutral portable Wasm actor state snapshot (`x86_64-linux <-> aarch64-linux`).
///
/// Serializes linear memory, canonical scalar globals, and idempotency metadata in
/// deterministic little-endian form sealed by BLAKE3 digests verified fail-closed before restore.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PortableActorSnapshotV1 {
    pub schema: String,
    pub actor_id: String,
    pub source_arch: PortableArch,
    pub module_blake3: String,
    pub linear_memory_pages: u32,
    pub linear_memory: Vec<u8>,
    pub linear_memory_blake3: String,
    pub globals_canonical: Vec<CanonicalGlobalEntry>,
    pub committed_seq: u64,
    pub idempotency_keys: BTreeSet<String>,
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
        for global in &self.globals_canonical {
            hash_len_prefixed(&mut hasher, global.name.as_bytes());
            hasher.update(&[u8::from(global.mutable)]);
            let mut val_buf = Vec::with_capacity(9);
            global.value.encode_le(&mut val_buf);
            hasher.update(&val_buf);
        }
        hasher.update(&self.committed_seq.to_le_bytes());
        hasher.update(&(self.idempotency_keys.len() as u64).to_le_bytes());
        for key in &self.idempotency_keys {
            hash_len_prefixed(&mut hasher, key.as_bytes());
        }
        format!("blake3:{}", hasher.finalize().to_hex())
    }

    /// Verifies schema, memory page bounds, `module_blake3` parity, `linear_memory_blake3`,
    /// canonical global ordering, and `snapshot_digest` fail-closed.
    pub fn verify(&self, expected_module_blake3: Option<&str>, max_memory_pages: u32) -> Result<(), WasmtimeHostError> {
        if self.schema != PORTABLE_SNAPSHOT_SCHEMA_V1 {
            return Err(WasmtimeHostError::InvalidSnapshot(format!("unsupported snapshot schema '{}'", self.schema)));
        }
        if self.actor_id.is_empty() {
            return Err(WasmtimeHostError::InvalidSnapshot("empty actor_id".into()));
        }
        if !is_valid_blake3_ref(&self.module_blake3) {
            return Err(WasmtimeHostError::InvalidSnapshot("invalid module_blake3 digest format".into()));
        }
        if !is_valid_blake3_ref(&self.linear_memory_blake3) {
            return Err(WasmtimeHostError::InvalidSnapshot("invalid linear_memory_blake3 digest format".into()));
        }
        if !is_valid_blake3_ref(&self.snapshot_digest) {
            return Err(WasmtimeHostError::InvalidSnapshot("invalid snapshot_digest format".into()));
        }
        if let Some(expected) = expected_module_blake3
            && self.module_blake3 != expected
        {
            return Err(WasmtimeHostError::ModuleDigestMismatch {
                expected: expected.to_string(),
                actual: self.module_blake3.clone(),
            });
        }
        let capped_pages = max_memory_pages.min(MAX_PORTABLE_MEMORY_PAGES);
        if self.linear_memory_pages == 0 || self.linear_memory_pages > capped_pages {
            return Err(WasmtimeHostError::MemoryPagesExceeded {
                observed: self.linear_memory_pages,
                limit: capped_pages,
            });
        }
        let expected_len = (self.linear_memory_pages as usize)
            .checked_mul(WASM_PAGE_SIZE_BYTES)
            .ok_or_else(|| WasmtimeHostError::InvalidSnapshot("linear memory length overflow".into()))?;
        if self.linear_memory.len() != expected_len {
            return Err(WasmtimeHostError::InvalidSnapshot(format!(
                "linear memory length {} != expected {} ({} pages)",
                self.linear_memory.len(),
                expected_len,
                self.linear_memory_pages
            )));
        }
        let computed_mem_ref = molten_preserves_shell::content_ref_from_bytes(&self.linear_memory);
        if computed_mem_ref != self.linear_memory_blake3 {
            return Err(WasmtimeHostError::LinearMemoryDigestMismatch {
                expected: self.linear_memory_blake3.clone(),
                actual: computed_mem_ref,
            });
        }
        if self.globals_canonical.len() > MAX_PORTABLE_GLOBALS {
            return Err(WasmtimeHostError::InvalidSnapshot(format!(
                "globals_canonical length {} exceeds limit {MAX_PORTABLE_GLOBALS}",
                self.globals_canonical.len()
            )));
        }
        if self.idempotency_keys.len() > MAX_PORTABLE_IDEMPOTENCY_KEYS {
            return Err(WasmtimeHostError::InvalidSnapshot(format!(
                "idempotency_keys length {} exceeds limit {MAX_PORTABLE_IDEMPOTENCY_KEYS}",
                self.idempotency_keys.len()
            )));
        }
        for pair in self.globals_canonical.windows(2) {
            if pair[0].name >= pair[1].name {
                return Err(WasmtimeHostError::InvalidSnapshot(
                    "globals_canonical must be strictly sorted with unique names".into(),
                ));
            }
        }
        let computed_digest = self.compute_digest();
        if computed_digest != self.snapshot_digest {
            return Err(WasmtimeHostError::SnapshotDigestMismatch {
                expected: self.snapshot_digest.clone(),
                actual: computed_digest,
            });
        }
        Ok(())
    }

    /// Serializes the snapshot into a canonical ISA-independent little-endian byte vector.
    pub fn to_canonical_bytes(&self) -> Result<Vec<u8>, WasmtimeHostError> {
        self.verify(None, MAX_PORTABLE_MEMORY_PAGES)?;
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
            .map_err(|_| WasmtimeHostError::InvalidSnapshot("too many globals".into()))?;
        out.extend_from_slice(&globals_len.to_le_bytes());
        for global in &self.globals_canonical {
            write_len_str(&mut out, &global.name)?;
            out.push(u8::from(global.mutable));
            global.value.encode_le(&mut out);
        }
        out.extend_from_slice(&self.committed_seq.to_le_bytes());
        let keys_len = u32::try_from(self.idempotency_keys.len())
            .map_err(|_| WasmtimeHostError::InvalidSnapshot("too many idempotency keys".into()))?;
        out.extend_from_slice(&keys_len.to_le_bytes());
        for key in &self.idempotency_keys {
            write_len_str(&mut out, key)?;
        }
        write_len_str(&mut out, &self.snapshot_digest)?;
        Ok(out)
    }

    /// Decodes a canonical little-endian byte buffer and verifies all integrity digests
    /// fail-closed.
    pub fn from_canonical_bytes(bytes: &[u8], max_memory_pages: u32) -> Result<Self, WasmtimeHostError> {
        let mut cursor = WireCursor::new(bytes);
        let magic = cursor.read_array::<8>()?;
        if &magic != SNAPSHOT_WIRE_MAGIC {
            return Err(WasmtimeHostError::InvalidSnapshot("invalid portable snapshot magic header".into()));
        }
        let schema = cursor.read_string()?;
        let actor_id = cursor.read_string()?;
        let source_arch = PortableArch::from_tag_byte(cursor.read_u8()?)?;
        let module_blake3 = cursor.read_string()?;
        let linear_memory_pages = cursor.read_u32()?;
        let capped_pages = max_memory_pages.min(MAX_PORTABLE_MEMORY_PAGES);
        if linear_memory_pages == 0 || linear_memory_pages > capped_pages {
            return Err(WasmtimeHostError::MemoryPagesExceeded {
                observed: linear_memory_pages,
                limit: capped_pages,
            });
        }
        let expected_mem_len = (linear_memory_pages as usize)
            .checked_mul(WASM_PAGE_SIZE_BYTES)
            .ok_or_else(|| WasmtimeHostError::InvalidSnapshot("linear memory length overflow".into()))?;
        let declared_mem_len = cursor.read_u32()? as usize;
        if declared_mem_len != expected_mem_len {
            return Err(WasmtimeHostError::InvalidSnapshot(format!(
                "declared linear memory length {declared_mem_len} != expected {expected_mem_len} ({linear_memory_pages} pages)"
            )));
        }
        let linear_memory = cursor.read_slice(declared_mem_len)?.to_vec();
        let linear_memory_blake3 = cursor.read_string()?;
        let globals_len = cursor.read_u32()? as usize;
        if globals_len > MAX_PORTABLE_GLOBALS || globals_len > cursor.remaining() / MIN_WIRE_GLOBAL_BYTES {
            return Err(WasmtimeHostError::InvalidSnapshot(format!(
                "declared globals count {globals_len} exceeds wire/ceiling bounds"
            )));
        }
        let mut globals_canonical = Vec::new();
        globals_canonical
            .try_reserve_exact(globals_len)
            .map_err(|_| WasmtimeHostError::InvalidSnapshot("globals allocation exceeded".into()))?;
        for _ in 0..globals_len {
            let name = cursor.read_string()?;
            let mut_byte = cursor.read_u8()?;
            let mutable = match mut_byte {
                0 => false,
                1 => true,
                other => {
                    return Err(WasmtimeHostError::InvalidSnapshot(format!("invalid global mutability byte {other}")));
                }
            };
            let value = CanonicalGlobalValue::decode_le(&mut cursor)?;
            globals_canonical.push(CanonicalGlobalEntry { name, mutable, value });
        }
        let committed_seq = cursor.read_u64()?;
        let keys_len = cursor.read_u32()? as usize;
        if keys_len > MAX_PORTABLE_IDEMPOTENCY_KEYS || keys_len > cursor.remaining() / MIN_WIRE_KEY_BYTES {
            return Err(WasmtimeHostError::InvalidSnapshot(format!(
                "declared idempotency keys count {keys_len} exceeds wire/ceiling bounds"
            )));
        }
        let mut idempotency_keys = BTreeSet::new();
        let mut prev_key: Option<String> = None;
        for _ in 0..keys_len {
            let key = cursor.read_string()?;
            if let Some(prev) = &prev_key
                && prev >= &key
            {
                return Err(WasmtimeHostError::InvalidSnapshot(
                    "idempotency_keys must be strictly sorted and unique on the wire".into(),
                ));
            }
            prev_key = Some(key.clone());
            idempotency_keys.insert(key);
        }
        let snapshot_digest = cursor.read_string()?;
        if !cursor.is_eof() {
            return Err(WasmtimeHostError::InvalidSnapshot("trailing bytes after portable snapshot payload".into()));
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
        Ok(snapshot)
    }
}

/// Strict resource bounds enforced by [`WasmtimeEffectHost`] via `consume_fuel(true)` and
/// [`wasmtime::StoreLimitsBuilder`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WasmtimeHostLimits {
    pub max_memory_pages: u32,
    pub max_table_elements: usize,
    pub max_instances: usize,
    pub turn_fuel_budget: u64,
    pub effect_budget: EffectBudget,
}

impl Default for WasmtimeHostLimits {
    fn default() -> Self {
        Self {
            max_memory_pages: 16,
            max_table_elements: 128,
            max_instances: 1,
            turn_fuel_budget: 1_000_000,
            effect_budget: EffectBudget::default(),
        }
    }
}

impl WasmtimeHostLimits {
    pub fn validate(&self) -> Result<(), WasmtimeHostError> {
        if self.max_memory_pages == 0 || self.max_memory_pages > MAX_PORTABLE_MEMORY_PAGES {
            return Err(WasmtimeHostError::InvalidLimits(format!(
                "max_memory_pages {} must be in 1..={MAX_PORTABLE_MEMORY_PAGES}",
                self.max_memory_pages
            )));
        }
        if self.max_instances == 0 || self.turn_fuel_budget == 0 {
            return Err(WasmtimeHostError::InvalidLimits(
                "max_instances and turn_fuel_budget must be strictly positive".into(),
            ));
        }
        self.effect_budget.validate().map_err(WasmtimeHostError::EffectDenied)?;
        Ok(())
    }

    fn max_memory_bytes(&self) -> Result<usize, WasmtimeHostError> {
        (self.max_memory_pages as usize)
            .checked_mul(WASM_PAGE_SIZE_BYTES)
            .ok_or_else(|| WasmtimeHostError::InvalidLimits("memory byte limit overflow".into()))
    }
}

/// Deterministic outcome of one idempotent guest actor turn in [`WasmtimeEffectHost`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WasmTurnOutcome {
    pub return_value: i64,
    pub deduplicated: bool,
    pub committed_seq: u64,
    pub fuel_consumed: u64,
}

/// Fail-closed errors returned by [`WasmtimeEffectHost`] and [`PortableActorSnapshotV1`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WasmtimeHostError {
    InvalidLimits(String),
    CompilationFailed(String),
    InstantiationFailed(String),
    MissingMemoryExport,
    MissingExport(String),
    MemoryOutOfBounds(String),
    MemoryPagesExceeded { observed: u32, limit: u32 },
    MemorySizeMismatch { instance_pages: u32, snapshot_pages: u32 },
    UnsupportedGlobalType(String),
    GlobalRestoreFailed { name: String, detail: String },
    EffectDenied(EffectDispatchError),
    FuelExhausted,
    Trap(String),
    SequenceOverflow,
    InvalidSnapshot(String),
    ModuleDigestMismatch { expected: String, actual: String },
    LinearMemoryDigestMismatch { expected: String, actual: String },
    SnapshotDigestMismatch { expected: String, actual: String },
}

impl fmt::Display for WasmtimeHostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLimits(msg) => write!(f, "invalid wasmtime host limits: {msg}"),
            Self::CompilationFailed(msg) => write!(f, "wasmtime module compilation failed: {msg}"),
            Self::InstantiationFailed(msg) => write!(f, "wasmtime instantiation failed: {msg}"),
            Self::MissingMemoryExport => f.write_str("guest module does not export linear memory 'memory'"),
            Self::MissingExport(name) => write!(f, "guest module missing export '{name}'"),
            Self::MemoryOutOfBounds(msg) => write!(f, "guest memory out of bounds: {msg}"),
            Self::MemoryPagesExceeded { observed, limit } => {
                write!(f, "guest memory pages {observed} exceed limit {limit}")
            }
            Self::MemorySizeMismatch {
                instance_pages,
                snapshot_pages,
            } => write!(f, "instance initial pages {instance_pages} > snapshot pages {snapshot_pages}"),
            Self::UnsupportedGlobalType(ty) => write!(f, "unsupported non-portable global type {ty}"),
            Self::GlobalRestoreFailed { name, detail } => write!(f, "failed to restore global '{name}': {detail}"),
            Self::EffectDenied(err) => write!(f, "typed effect denied: {err:?}"),
            Self::FuelExhausted => f.write_str("wasmtime execution fuel exhausted"),
            Self::Trap(msg) => write!(f, "wasmtime guest trap: {msg}"),
            Self::SequenceOverflow => f.write_str("actor committed sequence overflow"),
            Self::InvalidSnapshot(msg) => write!(f, "invalid portable actor snapshot: {msg}"),
            Self::ModuleDigestMismatch { expected, actual } => {
                write!(f, "module_blake3 mismatch: expected {expected}, got {actual}")
            }
            Self::LinearMemoryDigestMismatch { expected, actual } => {
                write!(f, "linear_memory_blake3 mismatch: expected {expected}, got {actual}")
            }
            Self::SnapshotDigestMismatch { expected, actual } => {
                write!(f, "snapshot_digest mismatch: expected {expected}, got {actual}")
            }
        }
    }
}

impl std::error::Error for WasmtimeHostError {}

struct HostStoreData<B: EffectBackend> {
    limits: wasmtime::StoreLimits,
    dispatcher: TypedEffectDispatcher<B>,
    last_effect_error: Option<EffectDispatchError>,
}

/// Real Wasmtime 49 host executing compiled Wasm modules with strict fuel metering
/// (`consume_fuel(true)`), [`wasmtime::StoreLimitsBuilder`] memory/table bounds,
/// capability-gated [`TypedEffectDispatcher`] bridging (`molten.wasm.component.effects.v1`),
/// and portable cross-ISA [`PortableActorSnapshotV1`] capture/restore.
pub struct WasmtimeEffectHost<B: EffectBackend + 'static> {
    actor_id: String,
    host_arch: PortableArch,
    module_blake3: String,
    limits: WasmtimeHostLimits,
    _engine: wasmtime::Engine,
    module: wasmtime::Module,
    store: wasmtime::Store<HostStoreData<B>>,
    instance: wasmtime::Instance,
    committed_seq: u64,
    idempotency_keys: BTreeSet<String>,
}

impl<B: EffectBackend + 'static> WasmtimeEffectHost<B> {
    /// Compiles and instantiates a real Wasm module on a fresh Wasmtime 49 [`wasmtime::Engine`]
    /// and [`wasmtime::Store`] with fuel metering, memory bounds, and typed effect host imports.
    pub fn new(
        actor_id: impl Into<String>,
        host_arch: PortableArch,
        wasm_bytes: &[u8],
        allowed_capabilities: &[EffectCapability],
        limits: WasmtimeHostLimits,
        backend: B,
    ) -> Result<Self, WasmtimeHostError> {
        let actor_id = actor_id.into();
        if actor_id.is_empty() {
            return Err(WasmtimeHostError::InvalidLimits("actor_id must not be empty".into()));
        }
        limits.validate()?;
        let max_memory_bytes = limits.max_memory_bytes()?;
        let module_blake3 = molten_preserves_shell::content_ref_from_bytes(wasm_bytes);

        let mut config = wasmtime::Config::new();
        config.consume_fuel(true);
        // Canonicalize NaN bit patterns for bit-exact cross-ISA (x86_64 <-> aarch64) parity.
        config.cranelift_nan_canonicalization(true);
        let engine = wasmtime::Engine::new(&config).map_err(|e| WasmtimeHostError::CompilationFailed(e.to_string()))?;
        let module = wasmtime::Module::from_binary(&engine, wasm_bytes)
            .map_err(|e| WasmtimeHostError::CompilationFailed(e.to_string()))?;

        let store_limits = wasmtime::StoreLimitsBuilder::new()
            .memory_size(max_memory_bytes)
            .table_elements(limits.max_table_elements)
            .instances(limits.max_instances)
            .memories(1)
            .tables(1)
            .build();
        let dispatcher =
            TypedEffectDispatcher::new(actor_id.clone(), 0, allowed_capabilities, limits.effect_budget, backend)
                .map_err(WasmtimeHostError::EffectDenied)?;
        let mut store = wasmtime::Store::new(&engine, HostStoreData {
            limits: store_limits,
            dispatcher,
            last_effect_error: None,
        });
        store.limiter(|data| &mut data.limits);
        store
            .set_fuel(limits.turn_fuel_budget)
            .map_err(|e| WasmtimeHostError::InstantiationFailed(e.to_string()))?;

        let mut linker = wasmtime::Linker::new(&engine);
        link_typed_effect_imports(&mut linker)?;

        let instance = linker
            .instantiate(&mut store, &module)
            .map_err(|e| WasmtimeHostError::InstantiationFailed(e.to_string()))?;
        let memory = instance.get_memory(&mut store, "memory").ok_or(WasmtimeHostError::MissingMemoryExport)?;
        let initial_pages = u32::try_from(memory.size(&store))
            .map_err(|_| WasmtimeHostError::InvalidLimits("guest memory pages exceed u32".into()))?;
        if initial_pages == 0 || initial_pages > limits.max_memory_pages {
            return Err(WasmtimeHostError::MemoryPagesExceeded {
                observed: initial_pages,
                limit: limits.max_memory_pages,
            });
        }

        Ok(Self {
            actor_id,
            host_arch,
            module_blake3,
            limits,
            _engine: engine,
            module,
            store,
            instance,
            committed_seq: 0,
            idempotency_keys: BTreeSet::new(),
        })
    }

    /// Executes an idempotent guest turn export `fn(i64) -> i64` under fresh per-turn fuel limits.
    ///
    /// Already-committed `command_id`s are deduplicated immediately with ZERO guest execution and
    /// ZERO duplicate side effects.
    pub fn execute_turn_idempotent(
        &mut self,
        command_id: &str,
        export_name: &str,
        arg: i64,
    ) -> Result<WasmTurnOutcome, WasmtimeHostError> {
        if self.idempotency_keys.contains(command_id) {
            return Ok(WasmTurnOutcome {
                return_value: 0,
                deduplicated: true,
                committed_seq: self.committed_seq,
                fuel_consumed: 0,
            });
        }
        let next_seq = self.committed_seq.checked_add(1).ok_or(WasmtimeHostError::SequenceOverflow)?;
        let (return_value, fuel_consumed) = self.call_export_i64(export_name, arg)?;
        self.committed_seq = next_seq;
        self.idempotency_keys.insert(command_id.to_string());
        Ok(WasmTurnOutcome {
            return_value,
            deduplicated: false,
            committed_seq: self.committed_seq,
            fuel_consumed,
        })
    }

    /// Invokes a guest export `fn(i64) -> i64` with strict per-call Wasmtime fuel accounting.
    pub fn call_export_i64(&mut self, export_name: &str, arg: i64) -> Result<(i64, u64), WasmtimeHostError> {
        self.store.data_mut().last_effect_error = None;
        self.store
            .set_fuel(self.limits.turn_fuel_budget)
            .map_err(|e| WasmtimeHostError::Trap(e.to_string()))?;
        let func = self
            .instance
            .get_typed_func::<i64, i64>(&mut self.store, export_name)
            .map_err(|_| WasmtimeHostError::MissingExport(export_name.to_string()))?;
        match func.call(&mut self.store, arg) {
            Ok(value) => {
                let remaining = self.store.get_fuel().map_err(|e| WasmtimeHostError::Trap(e.to_string()))?;
                let consumed = self.limits.turn_fuel_budget.saturating_sub(remaining);
                Ok((value, consumed))
            }
            Err(err) => {
                if let Some(effect_err) = self.store.data_mut().last_effect_error.take() {
                    return Err(WasmtimeHostError::EffectDenied(effect_err));
                }
                if err.downcast_ref::<wasmtime::Trap>() == Some(&wasmtime::Trap::OutOfFuel) {
                    return Err(WasmtimeHostError::FuelExhausted);
                }
                Err(WasmtimeHostError::Trap(err.to_string()))
            }
        }
    }

    /// Writes bytes directly into guest linear memory with strict bounds checking.
    pub fn write_linear_memory(&mut self, offset: usize, bytes: &[u8]) -> Result<(), WasmtimeHostError> {
        let memory =
            self.instance.get_memory(&mut self.store, "memory").ok_or(WasmtimeHostError::MissingMemoryExport)?;
        memory
            .write(&mut self.store, offset, bytes)
            .map_err(|e| WasmtimeHostError::MemoryOutOfBounds(e.to_string()))
    }

    /// Reads bytes directly from guest linear memory with strict bounds checking before allocation.
    pub fn read_linear_memory(&mut self, offset: usize, len: usize) -> Result<Vec<u8>, WasmtimeHostError> {
        let memory =
            self.instance.get_memory(&mut self.store, "memory").ok_or(WasmtimeHostError::MissingMemoryExport)?;
        let mem_len = memory.data_size(&self.store);
        if offset.checked_add(len).is_none_or(|end| end > mem_len) {
            return Err(WasmtimeHostError::MemoryOutOfBounds(format!(
                "read range {offset}..+{len} exceeds linear memory size {mem_len}"
            )));
        }
        let mut buf = vec![0u8; len];
        memory
            .read(&self.store, offset, &mut buf)
            .map_err(|e| WasmtimeHostError::MemoryOutOfBounds(e.to_string()))?;
        Ok(buf)
    }

    /// Captures an architecture-neutral [`PortableActorSnapshotV1`] sealed with BLAKE3 digests.
    pub fn snapshot(&mut self) -> Result<PortableActorSnapshotV1, WasmtimeHostError> {
        let memory =
            self.instance.get_memory(&mut self.store, "memory").ok_or(WasmtimeHostError::MissingMemoryExport)?;
        let pages = u32::try_from(memory.size(&self.store))
            .map_err(|_| WasmtimeHostError::InvalidSnapshot("linear memory pages exceed u32".into()))?;
        if pages == 0 || pages > self.limits.max_memory_pages {
            return Err(WasmtimeHostError::MemoryPagesExceeded {
                observed: pages,
                limit: self.limits.max_memory_pages,
            });
        }
        let linear_memory = memory.data(&self.store).to_vec();
        let linear_memory_blake3 = molten_preserves_shell::content_ref_from_bytes(&linear_memory);

        let global_names: Vec<String> = self
            .module
            .exports()
            .filter_map(|exp| matches!(exp.ty(), wasmtime::ExternType::Global(_)).then(|| exp.name().to_string()))
            .collect();
        let mut globals_canonical = Vec::with_capacity(global_names.len());
        for name in global_names {
            if let Some(global) = self.instance.get_global(&mut self.store, &name) {
                let mutable = matches!(global.ty(&self.store).mutability(), wasmtime::Mutability::Var);
                let raw_val = global.get(&mut self.store);
                let value = CanonicalGlobalValue::from_wasmtime_val(raw_val)?;
                globals_canonical.push(CanonicalGlobalEntry { name, mutable, value });
            }
        }
        globals_canonical.sort_by(|a, b| a.name.cmp(&b.name));

        let mut snapshot = PortableActorSnapshotV1 {
            schema: PORTABLE_SNAPSHOT_SCHEMA_V1.to_string(),
            actor_id: self.actor_id.clone(),
            source_arch: self.host_arch,
            module_blake3: self.module_blake3.clone(),
            linear_memory_pages: pages,
            linear_memory,
            linear_memory_blake3,
            globals_canonical,
            committed_seq: self.committed_seq,
            idempotency_keys: self.idempotency_keys.clone(),
            snapshot_digest: String::new(),
        };
        snapshot.snapshot_digest = snapshot.compute_digest();
        snapshot.verify(Some(&self.module_blake3), self.limits.max_memory_pages)?;
        Ok(snapshot)
    }

    /// Verifies `snapshot` fail-closed and restores it into a brand-new Wasmtime 49
    /// [`wasmtime::Engine`] and [`wasmtime::Store`] tagged with `target_arch`.
    pub fn restore_from_snapshot(
        target_arch: PortableArch,
        wasm_bytes: &[u8],
        snapshot: &PortableActorSnapshotV1,
        allowed_capabilities: &[EffectCapability],
        limits: WasmtimeHostLimits,
        backend: B,
    ) -> Result<Self, WasmtimeHostError> {
        limits.validate()?;
        let module_blake3 = molten_preserves_shell::content_ref_from_bytes(wasm_bytes);
        snapshot.verify(Some(&module_blake3), limits.max_memory_pages)?;

        let mut host =
            Self::new(snapshot.actor_id.clone(), target_arch, wasm_bytes, allowed_capabilities, limits, backend)?;
        let memory =
            host.instance.get_memory(&mut host.store, "memory").ok_or(WasmtimeHostError::MissingMemoryExport)?;
        let current_pages = u32::try_from(memory.size(&host.store))
            .map_err(|_| WasmtimeHostError::InvalidSnapshot("instance pages exceed u32".into()))?;
        if current_pages > snapshot.linear_memory_pages {
            return Err(WasmtimeHostError::MemorySizeMismatch {
                instance_pages: current_pages,
                snapshot_pages: snapshot.linear_memory_pages,
            });
        }
        if current_pages < snapshot.linear_memory_pages {
            let delta = u64::from(snapshot.linear_memory_pages - current_pages);
            memory
                .grow(&mut host.store, delta)
                .map_err(|e| WasmtimeHostError::MemoryOutOfBounds(e.to_string()))?;
        }
        let target_mem = memory.data_mut(&mut host.store);
        if target_mem.len() != snapshot.linear_memory.len() {
            return Err(WasmtimeHostError::InvalidSnapshot(format!(
                "restored linear memory size {} != snapshot size {}",
                target_mem.len(),
                snapshot.linear_memory.len()
            )));
        }
        target_mem.copy_from_slice(&snapshot.linear_memory);

        let exported_global_count =
            host.module.exports().filter(|exp| matches!(exp.ty(), wasmtime::ExternType::Global(_))).count();
        if snapshot.globals_canonical.len() != exported_global_count {
            return Err(WasmtimeHostError::GlobalRestoreFailed {
                name: "<exported-globals>".into(),
                detail: format!(
                    "snapshot global count {} != module exported global count {exported_global_count}",
                    snapshot.globals_canonical.len()
                ),
            });
        }

        for entry in &snapshot.globals_canonical {
            let Some(global) = host.instance.get_global(&mut host.store, &entry.name) else {
                return Err(WasmtimeHostError::GlobalRestoreFailed {
                    name: entry.name.clone(),
                    detail: "missing exported global in target module".into(),
                });
            };
            let target_mutable = matches!(global.ty(&host.store).mutability(), wasmtime::Mutability::Var);
            if target_mutable != entry.mutable {
                return Err(WasmtimeHostError::GlobalRestoreFailed {
                    name: entry.name.clone(),
                    detail: "mutability mismatch between snapshot and target module".into(),
                });
            }
            if entry.mutable {
                global.set(&mut host.store, entry.value.to_wasmtime_val()).map_err(|e| {
                    WasmtimeHostError::GlobalRestoreFailed {
                        name: entry.name.clone(),
                        detail: e.to_string(),
                    }
                })?;
            } else {
                let current_val = CanonicalGlobalValue::from_wasmtime_val(global.get(&mut host.store))?;
                if current_val != entry.value {
                    return Err(WasmtimeHostError::GlobalRestoreFailed {
                        name: entry.name.clone(),
                        detail: "immutable global value mismatch".into(),
                    });
                }
            }
        }

        host.committed_seq = snapshot.committed_seq;
        host.idempotency_keys = snapshot.idempotency_keys.clone();
        Ok(host)
    }

    pub fn actor_id(&self) -> &str {
        &self.actor_id
    }

    pub const fn host_arch(&self) -> PortableArch {
        self.host_arch
    }

    pub fn module_blake3(&self) -> &str {
        &self.module_blake3
    }

    pub const fn committed_seq(&self) -> u64 {
        self.committed_seq
    }

    pub fn idempotency_keys(&self) -> &BTreeSet<String> {
        &self.idempotency_keys
    }

    pub fn effect_profile_id(&self) -> &'static str {
        EFFECT_PROFILE_ID
    }

    pub fn receipts(&self) -> &[EffectAuditReceipt] {
        self.store.data().dispatcher.receipts()
    }
}

fn link_typed_effect_imports<B: EffectBackend + 'static>(
    linker: &mut wasmtime::Linker<HostStoreData<B>>,
) -> Result<(), WasmtimeHostError> {
    linker
        .func_wrap(
            WASMTIME_EFFECT_IMPORT_MODULE,
            EFFECT_HOSTCALL_NAME,
            |mut caller: wasmtime::Caller<'_, HostStoreData<B>>,
             req_ptr: i32,
             req_len: i32,
             resp_ptr: i32,
             resp_cap: i32|
             -> wasmtime::Result<i32> {
                handle_effect_import(&mut caller, req_ptr, req_len, resp_ptr, resp_cap)
            },
        )
        .map_err(|e| WasmtimeHostError::InstantiationFailed(e.to_string()))?;

    linker
        .func_wrap(
            WASMTIME_HOSTCALL_IMPORT_MODULE,
            EFFECT_HOSTCALL_NAME,
            |mut caller: wasmtime::Caller<'_, HostStoreData<B>>, req_ptr: i32, req_len: i32| -> wasmtime::Result<i64> {
                let Some(wasmtime::Extern::Memory(memory)) = caller.get_export("memory") else {
                    return Err(wasmtime::format_err!("guest module missing exported linear memory"));
                };
                let mem_len = memory.data_size(&caller);
                if HOSTCALL_RESPONSE_OFFSET >= mem_len {
                    caller.data_mut().last_effect_error = Some(EffectDispatchError::MemoryExceeded {
                        requested: 1,
                        remaining: 0,
                    });
                    return Err(wasmtime::format_err!("hostcall response offset out of guest linear memory bounds"));
                }
                let max_resp = caller.data().dispatcher.budget().max_payload_bytes;
                let available = mem_len.saturating_sub(HOSTCALL_RESPONSE_OFFSET);
                let clamped_cap = max_resp.min(available);
                let resp_cap = i32::try_from(clamped_cap).unwrap_or(i32::MAX);
                let resp_ptr = i32::try_from(HOSTCALL_RESPONSE_OFFSET).unwrap_or(4096);
                let written = handle_effect_import(&mut caller, req_ptr, req_len, resp_ptr, resp_cap)?;
                let packed = ((HOSTCALL_RESPONSE_OFFSET as u64) << 32) | (written as u64);
                Ok(packed as i64)
            },
        )
        .map_err(|e| WasmtimeHostError::InstantiationFailed(e.to_string()))?;
    Ok(())
}

fn handle_effect_import<B: EffectBackend + 'static>(
    caller: &mut wasmtime::Caller<'_, HostStoreData<B>>,
    req_ptr: i32,
    req_len: i32,
    resp_ptr: i32,
    resp_cap: i32,
) -> wasmtime::Result<i32> {
    if req_ptr < 0 || req_len < 0 || resp_ptr < 0 || resp_cap < 0 {
        return Err(wasmtime::format_err!("negative pointer or length in typed effect hostcall"));
    }
    let req_offset = req_ptr as usize;
    let req_size = req_len as usize;
    let resp_offset = resp_ptr as usize;
    let resp_capacity = resp_cap as usize;

    let max_payload = caller.data().dispatcher.budget().max_payload_bytes;
    if req_size > max_payload {
        caller.data_mut().last_effect_error = Some(EffectDispatchError::PayloadLimitExceeded {
            observed: req_size,
            limit: max_payload,
        });
        return Err(wasmtime::format_err!("typed effect request exceeds max_payload_bytes"));
    }

    let Some(wasmtime::Extern::Memory(memory)) = caller.get_export("memory") else {
        return Err(wasmtime::format_err!("guest module missing exported linear memory"));
    };
    let mem_len = memory.data_size(&*caller);
    if req_offset.checked_add(req_size).is_none_or(|end| end > mem_len) {
        caller.data_mut().last_effect_error = Some(EffectDispatchError::MemoryExceeded {
            requested: req_size,
            remaining: mem_len.saturating_sub(req_offset),
        });
        return Err(wasmtime::format_err!("effect request buffer out of guest linear memory bounds"));
    }
    if resp_offset.checked_add(resp_capacity).is_none_or(|end| end > mem_len) {
        caller.data_mut().last_effect_error = Some(EffectDispatchError::MemoryExceeded {
            requested: resp_capacity,
            remaining: mem_len.saturating_sub(resp_offset),
        });
        return Err(wasmtime::format_err!("effect response buffer out of guest linear memory bounds"));
    }

    let mut req_bytes = vec![0u8; req_size];
    memory
        .read(&*caller, req_offset, &mut req_bytes)
        .map_err(|e| wasmtime::format_err!("effect request memory read failed: {e}"))?;

    let reply_bytes = match caller.data_mut().dispatcher.dispatch_wire(&req_bytes) {
        Ok(bytes) => bytes,
        Err(err) => {
            let msg = format!("typed effect denied: {err:?}");
            caller.data_mut().last_effect_error = Some(err);
            return Err(wasmtime::format_err!("{msg}"));
        }
    };

    if reply_bytes.len() > resp_capacity {
        caller.data_mut().last_effect_error = Some(EffectDispatchError::MemoryExceeded {
            requested: reply_bytes.len(),
            remaining: resp_capacity,
        });
        return Err(wasmtime::format_err!("typed effect response exceeds guest buffer capacity"));
    }
    memory
        .write(&mut *caller, resp_offset, &reply_bytes)
        .map_err(|e| wasmtime::format_err!("effect response memory write failed: {e}"))?;
    i32::try_from(reply_bytes.len()).map_err(|_| wasmtime::format_err!("effect response length exceeds i32"))
}

fn is_valid_blake3_ref(digest: &str) -> bool {
    let Some(hex) = digest.strip_prefix("blake3:") else {
        return false;
    };
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hash_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn write_len_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), WasmtimeHostError> {
    let len = u32::try_from(bytes.len())
        .map_err(|_| WasmtimeHostError::InvalidSnapshot("field length exceeds u32".into()))?;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn write_len_str(out: &mut Vec<u8>, text: &str) -> Result<(), WasmtimeHostError> {
    write_len_bytes(out, text.as_bytes())
}

struct WireCursor<'a> {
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

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], WasmtimeHostError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| WasmtimeHostError::InvalidSnapshot("wire cursor overflow".into()))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| WasmtimeHostError::InvalidSnapshot("truncated portable snapshot bytes".into()))?;
        self.pos = end;
        Ok(slice)
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], WasmtimeHostError> {
        let slice = self.read_slice(N)?;
        let mut arr = [0u8; N];
        arr.copy_from_slice(slice);
        Ok(arr)
    }

    fn read_u8(&mut self) -> Result<u8, WasmtimeHostError> {
        Ok(self.read_array::<1>()?[0])
    }

    fn read_u32(&mut self) -> Result<u32, WasmtimeHostError> {
        Ok(u32::from_le_bytes(self.read_array::<4>()?))
    }

    fn read_u64(&mut self) -> Result<u64, WasmtimeHostError> {
        Ok(u64::from_le_bytes(self.read_array::<8>()?))
    }

    fn read_bytes(&mut self) -> Result<Vec<u8>, WasmtimeHostError> {
        let len = self.read_u32()? as usize;
        Ok(self.read_slice(len)?.to_vec())
    }

    fn read_string(&mut self) -> Result<String, WasmtimeHostError> {
        let raw = self.read_bytes()?;
        String::from_utf8(raw).map_err(|_| WasmtimeHostError::InvalidSnapshot("non-utf8 string in snapshot".into()))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::guest_sdk::EffectRequest;
    use crate::guest_sdk::EffectResponse;

    #[derive(Default)]
    struct TestBackend {
        kv: BTreeMap<String, Vec<u8>>,
    }

    impl EffectBackend for TestBackend {
        fn execute_effect(&mut self, _actor_id: &str, request: &EffectRequest) -> Result<EffectResponse, String> {
            match request {
                EffectRequest::KvRead { key } => Ok(EffectResponse::KvValue(self.kv.get(key).cloned())),
                EffectRequest::KvWrite { key, value } => {
                    self.kv.insert(key.clone(), value.clone());
                    Ok(EffectResponse::Ack)
                }
                EffectRequest::EmitTelemetry { .. }
                | EffectRequest::DataspaceRetract { .. }
                | EffectRequest::TimerSchedule { .. } => Ok(EffectResponse::Ack),
                EffectRequest::DataspaceAssert { .. } => Ok(EffectResponse::DataspaceHandle("h1".into())),
                EffectRequest::BlobGet { .. } => Ok(EffectResponse::BlobBytes(Vec::new())),
                EffectRequest::BlobPut { payload } => Ok(EffectResponse::BlobStored {
                    content_ref: molten_preserves_shell::content_ref_from_bytes(payload),
                }),
                EffectRequest::Unknown { effect_id, .. } => Err(format!("unknown:{effect_id}")),
            }
        }
    }

    #[test]
    fn portable_arch_and_snapshot_canonical_wire_roundtrip_verify_fail_closed() {
        for arch in [
            PortableArch::X86_64Linux,
            PortableArch::Aarch64Linux,
            PortableArch::Aarch64Darwin,
        ] {
            assert_eq!(PortableArch::from_tag_byte(arch.tag_byte()).unwrap(), arch);
            assert_eq!(PortableArch::from_str_strict(arch.as_str()).unwrap(), arch);
        }
        assert!(PortableArch::from_tag_byte(99).is_err());
        assert!(PortableArch::from_str_strict("mips-linux").is_err());

        let mem = vec![0x42u8; WASM_PAGE_SIZE_BYTES];
        let mem_ref = molten_preserves_shell::content_ref_from_bytes(&mem);
        let mod_ref = molten_preserves_shell::content_ref_from_bytes(b"module-bytes");
        let mut keys = BTreeSet::new();
        keys.insert("k1".to_string());
        keys.insert("k2".to_string());
        let mut snap = PortableActorSnapshotV1 {
            schema: PORTABLE_SNAPSHOT_SCHEMA_V1.to_string(),
            actor_id: "actor-wire".into(),
            source_arch: PortableArch::X86_64Linux,
            module_blake3: mod_ref,
            linear_memory_pages: 1,
            linear_memory: mem,
            linear_memory_blake3: mem_ref,
            globals_canonical: vec![
                CanonicalGlobalEntry {
                    name: "a_i32".into(),
                    mutable: true,
                    value: CanonicalGlobalValue::I32(-7),
                },
                CanonicalGlobalEntry {
                    name: "b_f32".into(),
                    mutable: false,
                    value: CanonicalGlobalValue::F32Bits(3.5f32.to_bits()),
                },
            ],
            committed_seq: 4,
            idempotency_keys: keys,
            snapshot_digest: String::new(),
        };
        snap.snapshot_digest = snap.compute_digest();

        let bytes = snap.to_canonical_bytes().unwrap();
        let decoded = PortableActorSnapshotV1::from_canonical_bytes(&bytes, 16).unwrap();
        assert_eq!(decoded, snap);

        // Trailing bytes fail closed.
        let mut with_trailer = bytes.clone();
        with_trailer.push(0);
        assert!(PortableActorSnapshotV1::from_canonical_bytes(&with_trailer, 16).is_err());

        // Unsorted globals fail closed.
        let mut unsorted = snap.clone();
        unsorted.globals_canonical.reverse();
        unsorted.snapshot_digest = unsorted.compute_digest();
        assert!(unsorted.verify(None, 16).is_err());
    }

    #[test]
    fn wasmtime_host_bridges_legacy_hostcall_namespace_through_typed_dispatcher() {
        let wasm = wat::parse_str(
            r#"
            (module
              (import "molten:hostcall" "effect-request" (func $hc (param i32 i32) (result i64)))
              (memory (export "memory") 1 2)
              (func (export "ping") (param $len i64) (result i64)
                (call $hc (i32.const 1024) (i32.wrap_i64 (local.get $len)))
              )
            )
            "#,
        )
        .unwrap();
        let mut host = WasmtimeEffectHost::new(
            "actor-hc",
            PortableArch::X86_64Linux,
            &wasm,
            &[EffectCapability::KvWrite],
            WasmtimeHostLimits::default(),
            TestBackend::default(),
        )
        .unwrap();
        let req = EffectRequest::KvWrite {
            key: "k".into(),
            value: b"v".to_vec(),
        }
        .encode_canonical()
        .unwrap();
        host.write_linear_memory(1024, &req).unwrap();
        let outcome = host.execute_turn_idempotent("hc-1", "ping", req.len() as i64).unwrap();
        let resp_ptr = ((outcome.return_value as u64) >> 32) as usize;
        let resp_len = ((outcome.return_value as u64) & 0xffff_ffff) as usize;
        assert_eq!(resp_ptr, HOSTCALL_RESPONSE_OFFSET);
        let resp_bytes = host.read_linear_memory(resp_ptr, resp_len).unwrap();
        assert_eq!(EffectResponse::decode_canonical(&resp_bytes, 65_536).unwrap(), EffectResponse::Ack);
        assert_eq!(host.receipts().len(), 1);
    }

    #[test]
    fn b1_n1_n3_wire_decoder_rejects_oom_counts_unsorted_keys_and_non_lowercase_hex() {
        let mem = vec![0u8; WASM_PAGE_SIZE_BYTES];
        let mem_ref = molten_preserves_shell::content_ref_from_bytes(&mem);
        let mod_ref = molten_preserves_shell::content_ref_from_bytes(b"mod-b1");

        // B1a: Huge globals_len (u32::MAX) fails closed before any pre-allocation.
        let mut crafted_globals = Vec::new();
        crafted_globals.extend_from_slice(SNAPSHOT_WIRE_MAGIC);
        write_len_str(&mut crafted_globals, PORTABLE_SNAPSHOT_SCHEMA_V1).unwrap();
        write_len_str(&mut crafted_globals, "actor-oom").unwrap();
        crafted_globals.push(PortableArch::X86_64Linux.tag_byte());
        write_len_str(&mut crafted_globals, &mod_ref).unwrap();
        crafted_globals.extend_from_slice(&1u32.to_le_bytes());
        write_len_bytes(&mut crafted_globals, &mem).unwrap();
        write_len_str(&mut crafted_globals, &mem_ref).unwrap();
        crafted_globals.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            PortableActorSnapshotV1::from_canonical_bytes(&crafted_globals, 4),
            Err(WasmtimeHostError::InvalidSnapshot(msg)) if msg.contains("globals count")
        ));

        // B1b: Huge keys_len (u32::MAX) fails closed before any pre-allocation.
        let mut crafted_keys = Vec::new();
        crafted_keys.extend_from_slice(SNAPSHOT_WIRE_MAGIC);
        write_len_str(&mut crafted_keys, PORTABLE_SNAPSHOT_SCHEMA_V1).unwrap();
        write_len_str(&mut crafted_keys, "actor-oom").unwrap();
        crafted_keys.push(PortableArch::X86_64Linux.tag_byte());
        write_len_str(&mut crafted_keys, &mod_ref).unwrap();
        crafted_keys.extend_from_slice(&1u32.to_le_bytes());
        write_len_bytes(&mut crafted_keys, &mem).unwrap();
        write_len_str(&mut crafted_keys, &mem_ref).unwrap();
        crafted_keys.extend_from_slice(&0u32.to_le_bytes()); // globals_len = 0
        crafted_keys.extend_from_slice(&0u64.to_le_bytes()); // committed_seq = 0
        crafted_keys.extend_from_slice(&u32::MAX.to_le_bytes()); // huge keys_len
        assert!(matches!(
            PortableActorSnapshotV1::from_canonical_bytes(&crafted_keys, 4),
            Err(WasmtimeHostError::InvalidSnapshot(msg)) if msg.contains("idempotency keys count")
        ));

        // B1c: Declared linear memory length mismatch or excessive page count fails closed before copy.
        let mut bad_pages = Vec::new();
        bad_pages.extend_from_slice(SNAPSHOT_WIRE_MAGIC);
        write_len_str(&mut bad_pages, PORTABLE_SNAPSHOT_SCHEMA_V1).unwrap();
        write_len_str(&mut bad_pages, "actor-oom").unwrap();
        bad_pages.push(PortableArch::X86_64Linux.tag_byte());
        write_len_str(&mut bad_pages, &mod_ref).unwrap();
        bad_pages.extend_from_slice(&99u32.to_le_bytes()); // > max_memory_pages (4)
        assert!(matches!(
            PortableActorSnapshotV1::from_canonical_bytes(&bad_pages, 4),
            Err(WasmtimeHostError::MemoryPagesExceeded { observed: 99, limit: 4 })
        ));

        let mut bad_mem_len = Vec::new();
        bad_mem_len.extend_from_slice(SNAPSHOT_WIRE_MAGIC);
        write_len_str(&mut bad_mem_len, PORTABLE_SNAPSHOT_SCHEMA_V1).unwrap();
        write_len_str(&mut bad_mem_len, "actor-oom").unwrap();
        bad_mem_len.push(PortableArch::X86_64Linux.tag_byte());
        write_len_str(&mut bad_mem_len, &mod_ref).unwrap();
        bad_mem_len.extend_from_slice(&1u32.to_le_bytes());
        bad_mem_len.extend_from_slice(&128u32.to_le_bytes()); // != 65536
        assert!(matches!(
            PortableActorSnapshotV1::from_canonical_bytes(&bad_mem_len, 4),
            Err(WasmtimeHostError::InvalidSnapshot(msg)) if msg.contains("declared linear memory length")
        ));

        // N1: Unsorted wire idempotency_keys fail closed.
        let mut unsorted_keys = Vec::new();
        unsorted_keys.extend_from_slice(SNAPSHOT_WIRE_MAGIC);
        write_len_str(&mut unsorted_keys, PORTABLE_SNAPSHOT_SCHEMA_V1).unwrap();
        write_len_str(&mut unsorted_keys, "actor-unsorted").unwrap();
        unsorted_keys.push(PortableArch::X86_64Linux.tag_byte());
        write_len_str(&mut unsorted_keys, &mod_ref).unwrap();
        unsorted_keys.extend_from_slice(&1u32.to_le_bytes());
        write_len_bytes(&mut unsorted_keys, &mem).unwrap();
        write_len_str(&mut unsorted_keys, &mem_ref).unwrap();
        unsorted_keys.extend_from_slice(&0u32.to_le_bytes());
        unsorted_keys.extend_from_slice(&0u64.to_le_bytes());
        unsorted_keys.extend_from_slice(&2u32.to_le_bytes());
        write_len_str(&mut unsorted_keys, "z-key").unwrap();
        write_len_str(&mut unsorted_keys, "a-key").unwrap();
        write_len_str(&mut unsorted_keys, &mod_ref).unwrap();
        assert!(matches!(
            PortableActorSnapshotV1::from_canonical_bytes(&unsorted_keys, 4),
            Err(WasmtimeHostError::InvalidSnapshot(msg)) if msg.contains("strictly sorted")
        ));

        // N3: Uppercase hex in blake3 digest fails closed.
        let upper_ref = format!("blake3:{}", "A".repeat(64));
        assert!(!is_valid_blake3_ref(&upper_ref));
        assert!(!is_valid_blake3_ref(&format!("blake3:{}", "g".repeat(64))));
        let mut bad_hex = PortableActorSnapshotV1 {
            schema: PORTABLE_SNAPSHOT_SCHEMA_V1.to_string(),
            actor_id: "actor-hex".into(),
            source_arch: PortableArch::X86_64Linux,
            module_blake3: upper_ref,
            linear_memory_pages: 1,
            linear_memory: mem,
            linear_memory_blake3: mem_ref,
            globals_canonical: Vec::new(),
            committed_seq: 0,
            idempotency_keys: BTreeSet::new(),
            snapshot_digest: String::new(),
        };
        bad_hex.snapshot_digest = bad_hex.compute_digest();
        assert!(matches!(bad_hex.verify(None, 4), Err(WasmtimeHostError::InvalidSnapshot(_))));
    }

    #[test]
    fn b2_restore_rejects_truncated_globals_canonical() {
        let wasm = wat::parse_str(
            r#"
            (module
              (memory (export "memory") 1 2)
              (global (export "counter") (mut i64) (i64.const 7))
              (global (export "version") i32 (i32.const 1))
            )
            "#,
        )
        .unwrap();
        let mut host = WasmtimeEffectHost::new(
            "actor-b2",
            PortableArch::X86_64Linux,
            &wasm,
            &[],
            WasmtimeHostLimits::default(),
            TestBackend::default(),
        )
        .unwrap();
        let mut truncated = host.snapshot().unwrap();
        assert_eq!(truncated.globals_canonical.len(), 2);
        truncated.globals_canonical.clear();
        truncated.snapshot_digest = truncated.compute_digest();

        let err = WasmtimeEffectHost::restore_from_snapshot(
            PortableArch::Aarch64Linux,
            &wasm,
            &truncated,
            &[],
            WasmtimeHostLimits::default(),
            TestBackend::default(),
        );
        assert!(matches!(err, Err(WasmtimeHostError::GlobalRestoreFailed { .. })));
    }

    #[test]
    fn b3_n2_oob_effect_buffers_prevent_backend_side_effects_and_oob_read_never_allocates() {
        use std::sync::Arc;
        use std::sync::atomic::AtomicUsize;
        use std::sync::atomic::Ordering;

        struct CountingBackend {
            calls: Arc<AtomicUsize>,
        }
        impl EffectBackend for CountingBackend {
            fn execute_effect(&mut self, _actor_id: &str, _request: &EffectRequest) -> Result<EffectResponse, String> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(EffectResponse::Ack)
            }
        }

        let wasm = wat::parse_str(
            r#"
            (module
              (import "molten:effects" "effect-request" (func $eff (param i32 i32 i32 i32) (result i32)))
              (memory (export "memory") 1 1)
              ;; Calls effect-request with OOB response buffer (65500 + 256 > 65536).
              (func (export "oob_resp") (param $req_len i64) (result i64)
                (i64.extend_i32_s (call $eff (i32.const 1024) (i32.wrap_i64 (local.get $req_len)) (i32.const 65500) (i32.const 256)))
              )
              ;; Calls effect-request with OOB request buffer (65530 + req_len > 65536).
              (func (export "oob_req") (param $req_len i64) (result i64)
                (i64.extend_i32_s (call $eff (i32.const 65530) (i32.wrap_i64 (local.get $req_len)) (i32.const 4096) (i32.const 256)))
              )
            )
            "#,
        )
        .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let mut host = WasmtimeEffectHost::new(
            "actor-b3",
            PortableArch::X86_64Linux,
            &wasm,
            &[EffectCapability::KvWrite],
            WasmtimeHostLimits::default(),
            CountingBackend { calls: calls.clone() },
        )
        .unwrap();
        let req = EffectRequest::KvWrite {
            key: "k".into(),
            value: b"v".to_vec(),
        }
        .encode_canonical()
        .unwrap();
        host.write_linear_memory(1024, &req).unwrap();

        // B3: OOB response buffer must fail closed BEFORE any backend side effect executes.
        let err_resp = host.call_export_i64("oob_resp", req.len() as i64);
        assert!(matches!(err_resp, Err(WasmtimeHostError::EffectDenied(EffectDispatchError::MemoryExceeded { .. }))));
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        // B3: OOB request buffer must fail closed BEFORE any backend side effect executes.
        let err_req = host.call_export_i64("oob_req", req.len() as i64);
        assert!(matches!(err_req, Err(WasmtimeHostError::EffectDenied(EffectDispatchError::MemoryExceeded { .. }))));
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        // N2: Huge or OOB read_linear_memory fails closed before allocating.
        assert!(matches!(host.read_linear_memory(0, usize::MAX), Err(WasmtimeHostError::MemoryOutOfBounds(_))));
        assert!(matches!(host.read_linear_memory(65_530, 16), Err(WasmtimeHostError::MemoryOutOfBounds(_))));
    }
}
