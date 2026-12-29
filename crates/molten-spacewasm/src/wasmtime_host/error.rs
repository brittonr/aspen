//! Resource limits, turn outcome, and fail-closed error definitions for
//! [`super::WasmtimeEffectHost`].

use std::fmt;

use super::MAX_PORTABLE_MEMORY_PAGES;
use super::WASM_PAGE_SIZE_BYTES;
use crate::guest_sdk::EffectBudget;
use crate::guest_sdk::EffectDispatchError;

/// Strict resource bounds enforced by [`super::WasmtimeEffectHost`] via `consume_fuel(true)` and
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

    pub(super) fn max_memory_bytes(&self) -> Result<usize, WasmtimeHostError> {
        usize::try_from(self.max_memory_pages)
            .ok()
            .and_then(|pages| pages.checked_mul(WASM_PAGE_SIZE_BYTES))
            .ok_or_else(|| WasmtimeHostError::InvalidLimits("memory byte limit overflow".into()))
    }
}

/// Deterministic outcome of one idempotent guest actor turn in [`super::WasmtimeEffectHost`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WasmTurnOutcome {
    pub return_value: i64,
    pub deduplicated: bool,
    pub committed_seq: u64,
    pub fuel_consumed: u64,
}

/// Fail-closed errors returned by [`super::WasmtimeEffectHost`] and
/// [`super::PortableActorSnapshotV1`].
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
