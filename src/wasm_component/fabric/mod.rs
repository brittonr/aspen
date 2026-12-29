//! Wasmtime 49 hostcall adapter and zero-adapter offline replay runtime for the separately
//! admitted `molten.wasm.component.fabric.v1` (`aspen:fabric@1.0.0`) closed no-WASI world.
//!
//! Leaves `molten.wasm.component.v1` and contract-only `molten.wasm.component.effects.v1`
//! (`execution_admitted = false`) completely untouched.
// r[impl molten.wasm_component.admitted_fabric_effect_world]
// r[impl molten.system_extension.fabric_component_execution]

pub mod adapter;
pub mod admission;
mod linker;
pub mod ports;
pub mod profile;
pub mod replay;
pub mod runtime;

pub use adapter::CancellationOwner;
pub use adapter::HostSession;
pub use adapter::HostcallOutcome;
pub use adapter::HostcallRequest;
pub use adapter::SessionConfig;
pub use admission::AdmittedArtifact;
pub use admission::ArtifactSource;
pub use admission::admit_artifact;
pub use ports::EffectLogPort;
pub use ports::FabricHostPort;
pub use ports::HostDispatch;
pub use ports::HostFuture;
pub use ports::HostPortError;
pub use ports::InMemory;
pub use ports::InMemoryEffectLog;
pub use ports::PersistedEffectRecord;
pub use ports::PersistedReservation;
pub use profile::build_wasmtime_engine;
pub use profile::r#ref;
pub use profile::supported;
pub use profile::tier_limits;
pub use profile::verify_effects_v1_inactive;
pub use replay::OfflineSession;
pub use replay::StepInput;
pub use replay::StepOutcome;
pub use runtime::Executor;
pub use runtime::LiveTurnInput;
pub use runtime::OfflineReplayInput;
pub use runtime::TurnOutput;

#[cfg(test)]
mod tests;
