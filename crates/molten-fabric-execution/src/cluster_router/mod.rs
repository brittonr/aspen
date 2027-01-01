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
pub use fault::ClusterRouterError;
pub use mesh::ClusterForwardTransport;
pub use mesh::ClusterInvocationReceipt;
pub use mesh::ClusterInvocationRequest;
pub use mesh::DormantWakeReceipt;
pub use mesh::FencedWriteAttempt;
pub use mesh::ForwardedActorFrame;
pub use mesh::RaftFailoverReceipt;
pub use mesh::RaftFailoverRequest;
pub use mesh::RecordingForwardTransport;
pub use mesh::UncertainEffectInput;
pub use mesh::UncertainEffectRecord;
pub use migration::PortableTransferRequest;
pub use types::ActorInvocationReceipt;
pub use types::ActorInvocationRequest;
pub use types::ActorLogEntry;
pub use types::ActorPlacementLease;
pub use types::ActorSnapshot;
pub use types::ActorStepResult;
pub use types::CROSS_ISA_MIGRATION_RECEIPT_SCHEMA_V1;
pub use types::ClusterActorHandler;
pub use types::ClusterNodeState;
pub use types::CrossIsaMigrationReceiptV1;
pub use types::FailoverReceipt;
pub use types::NodeArch;
pub use types::QUARANTINE_CAPSULE_RECORD_LABEL;
pub use types::QUARANTINE_CAPSULE_SCHEMA_V1;
pub use types::QuarantineReason;
pub use types::QuarantineReplayCapsule;
pub use wire::ActorSnapshotSealInput;
pub use wire::MAX_PORTABLE_MEMORY_PAGES;
pub use wire::PORTABLE_SNAPSHOT_SCHEMA_V1;
pub use wire::PortableActorSnapshotV1;
pub use wire::PortableGlobalEntry;
pub use wire::PortableGlobalValue;
pub use wire::WASM_PAGE_SIZE_BYTES;
