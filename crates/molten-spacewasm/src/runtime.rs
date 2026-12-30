//! Wasmtime 49 typed WIT effect host (`molten.wasm.component.effects.v1`) and
//! architecture-neutral [`PortableActorSnapshotV1`] capture/restore for cross-ISA
//! (`x86_64-linux <-> aarch64-linux`) live actor mobility.

mod bindings;
mod checkpoint;
mod codec;
mod driver;
mod fault;
mod isa;
mod mobility;
#[cfg(test)]
mod tests;

pub use checkpoint::CanonicalGlobalEntry;
pub use checkpoint::CanonicalGlobalValue;
pub use checkpoint::PortableActorSnapshotV1;
pub use driver::ActorInstanceSpec;
pub use driver::WasmtimeEffectHost;
pub use fault::WasmTurnOutcome;
pub use fault::WasmtimeHostError;
pub use fault::WasmtimeHostLimits;
pub use isa::PortableArch;
pub use mobility::RestoreSpec;

/// Canonical schema identifier for architecture-neutral portable Wasm actor snapshots.
pub const PORTABLE_SNAPSHOT_SCHEMA_V1: &str = "molten.wasm.portable-actor-snapshot.v1";
/// Wasm import module namespace for typed WIT effect requests.
pub const WASMTIME_EFFECT_IMPORT_MODULE: &str = "molten:effects";
/// Legacy SpaceWasm/Molten hostcall import module namespace also bridged to
/// [`crate::guest_sdk::TypedEffectDispatcher`].
pub const WASMTIME_HOSTCALL_IMPORT_MODULE: &str = "molten:hostcall";
/// Canonical Wasm linear memory page size in bytes (64 KiB).
pub const WASM_PAGE_SIZE_BYTES: usize = 65_536;
/// Hard ceiling on portable linear memory pages accepted during snapshot capture/restore.
pub const MAX_PORTABLE_MEMORY_PAGES: u32 = 256;
/// Hard ceiling on exported globals accepted in a portable actor snapshot.
pub const MAX_PORTABLE_GLOBALS: usize = 4_096;
/// Hard ceiling on idempotency keys accepted in a portable actor snapshot.
pub const MAX_PORTABLE_IDEMPOTENCY_KEYS: usize = 65_536;
