//! Replicated Raft coordination backend (`ReplicatedCoordinationBackend`) wiring
//! `molten-coordination-core` primitives (locks, leases, semaphores, counters, elections),
//! barriers, service registries, and Job DAG ownership onto live replicated Raft with
//! `ReadMode::Linearizable` and `ReadMode::LocalStale` while explicitly denying
//! `ReadMode::Lease` fail-closed.
// r[impl molten.coordination.replicated_raft_backend]

#[path = "backend.rs"]
mod adapter;
mod engine;
mod extensions;
mod mapping;
mod outcomes;
mod types;

#[cfg(test)]
mod tests;

pub use adapter::*;
pub use engine::*;
pub use outcomes::*;
pub use types::*;
