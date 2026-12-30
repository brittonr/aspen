//! Lease-fenced multi-node [`ClusterActorRouter`] with deterministic `B -> C -> B`
//! failover, idempotent zero-duplicate side-effect execution, and automatic
//! [`QuarantineReplayCapsule`] emission on actor trap, budget breach, or replay divergence.

mod digest;
mod error;
mod execution;
mod failover;
mod mesh;
mod migration;
mod portable;
mod router;
mod types;

#[cfg(test)]
mod tests;

pub use error::ClusterRouterError;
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
pub use portable::ActorSnapshotSealInput;
pub use portable::MAX_PORTABLE_MEMORY_PAGES;
pub use portable::PORTABLE_SNAPSHOT_SCHEMA_V1;
pub use portable::PortableActorSnapshotV1;
pub use portable::PortableGlobalEntry;
pub use portable::PortableGlobalValue;
pub use portable::WASM_PAGE_SIZE_BYTES;
pub use router::ClusterActorRouter;
pub use types::ActorExecutionReceipt;
pub use types::ActorExecutionRequest;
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
