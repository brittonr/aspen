//! Replicated Raft coordination backend (`ReplicatedCoordinationBackend`) wiring
//! `molten-coordination-core` primitives (locks, leases, semaphores, counters, elections),
//! barriers, service registries, and Job DAG ownership onto live replicated Raft with
//! `ReadMode::Linearizable` and `ReadMode::LocalStale` while explicitly denying
//! `ReadMode::Lease` fail-closed.
// r[impl molten.coordination.replicated_raft_backend]

#[path = "backend.rs"]
mod adapter;
#[path = "machine.rs"]
mod engine;
mod extensions;
mod mapping;
mod outcomes;
mod types;

#[cfg(test)]
mod tests;

pub use adapter::LocalOnlyCoordinationBackend;
pub use adapter::ReplicatedCoordinationBackend;
pub use engine::ReplicatedCoordinationMachine;
pub use engine::ReplicatedCoordinationStateMachine;
pub use outcomes::AppliedCoordinationResult;
pub use outcomes::CoordinationBackendError;
pub use outcomes::CoordinationDenial;
pub use outcomes::CoordinationOutcome;
pub use outcomes::CoordinationReadReceipt;
pub use outcomes::CoordinationSnapshotView;
pub use types::BarrierStateEntry;
pub use types::CoordinationCommand;
pub use types::CoordinationExecutionMode;
pub use types::JobOwnershipEntry;
pub use types::LocalOnlyReadMode;
pub use types::ServiceRegistrationEntry;
pub use types::WireFenceToken;
