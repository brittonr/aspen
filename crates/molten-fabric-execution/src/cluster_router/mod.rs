//! Lease-fenced multi-node [`ClusterActorRouter`] with deterministic `B -> C -> B`
//! failover, idempotent zero-duplicate side-effect execution, and automatic
//! [`QuarantineReplayCapsule`] emission on actor trap, budget breach, or replay divergence.

#[path = "../dispatch/broker.rs"]
mod broker;
#[path = "../dispatch/digest.rs"]
mod digest;
#[path = "../dispatch/execution.rs"]
mod execution;
#[path = "../dispatch/failover.rs"]
mod failover;
#[path = "../dispatch/fault.rs"]
mod fault;
#[path = "../dispatch/mesh/mod.rs"]
mod mesh;
#[path = "../dispatch/portable/migration.rs"]
mod migration;
#[path = "../dispatch/types.rs"]
mod types;
#[path = "../dispatch/portable/wire.rs"]
mod wire;

#[cfg(test)]
#[path = "../dispatch/tests/mod.rs"]
mod tests;

pub use broker::ClusterActorRouter;
pub use broker::LeaseRenewalRequest;
pub use failover::ActorHandoverRequest;
pub use failover::DrainFailbackRequest;
pub use fault::ClusterRouterError;
pub use mesh::*;
pub use migration::PortableSnapshotTransfer;
pub use migration::PortableTransferRequest;
pub use types::*;
pub use wire::*;
