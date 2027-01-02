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

mod host_facade {
    pub use super::adapter::CancellationOwner;
    pub use super::adapter::HostSession;
    pub use super::adapter::HostcallOutcome;
    pub use super::adapter::HostcallRequest;
    pub use super::adapter::SessionConfig;
    pub use super::admission::AdmittedArtifact;
    pub use super::admission::ArtifactSource;
    pub use super::admission::admit_artifact;
}

mod ports_facade {
    pub use super::ports::EffectLogPort;
    pub use super::ports::FabricHostPort;
    pub use super::ports::HostDispatch;
    pub use super::ports::HostFuture;
    pub use super::ports::HostPortError;
    pub use super::ports::InMemory;
    pub use super::ports::InMemoryEffectLog;
    pub use super::ports::PersistedEffectRecord;
    pub use super::ports::PersistedReservation;
}

mod runtime_facade {
    pub use super::profile::build_wasmtime_engine;
    pub use super::profile::r#ref;
    pub use super::profile::supported;
    pub use super::profile::tier_limits;
    pub use super::profile::verify_effects_v1_inactive;
    pub use super::replay::OfflineSession;
    pub use super::replay::StepInput;
    pub use super::replay::StepOutcome;
    pub use super::runtime::Executor;
    pub use super::runtime::LiveTurnInput;
    pub use super::runtime::OfflineReplayInput;
    pub use super::runtime::TurnOutput;
}

pub use self::host_facade::*;
pub use self::ports_facade::*;
pub use self::runtime_facade::*;

#[cfg(test)]
mod tests;
