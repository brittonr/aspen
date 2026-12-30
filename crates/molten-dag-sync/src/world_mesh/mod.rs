//! Linearizable world-commit, Prolly subtree, and Derive-the-World evidence proof DAG mesh
//! replication anchored to Raft `CanonicalWorldHeadClaim` head descriptors.
//!
//! Pure deterministic core with explicit effect ports (`LinearizableHeadPort`,
//! `EvidenceProofPort`, `DedupeLedgerPort`) so replication never trusts caller-asserted heads,
//! unverified evidence proofs, or duplicate/conflicting deliveries.

mod model;
mod replicate;

#[cfg(test)]
mod tests;

pub use model::DedupeDeliveryOutcome;
pub use model::DedupeLedgerPort;
pub use model::EvidenceProofPort;
pub use model::LinearizableHeadAnchor;
pub use model::LinearizableHeadAnchorInput;
pub use model::LinearizableHeadPort;
pub use model::ReplicatedWorldArtifact;
pub use model::WorldArtifactKind;
pub use model::WorldMeshError;
pub use model::WorldMeshReplicationReceipt;
pub use replicate::SyncBatchInput;
pub use replicate::SyncPorts;
pub use replicate::project_world_mesh_dag;
pub use replicate::replicate_world_mesh;
pub use replicate::verify_world_mesh_receipt;

/// Canonical schema identifier for Wave 9 linearizable world-mesh replication receipts.
pub const WORLD_MESH_REPLICATION_SCHEMA_V1: &str = "aspen.world-mesh-replication.v1";

/// Canonical schema identifier for linearizable Raft-anchored world head descriptors.
pub const WORLD_MESH_HEAD_CLAIM_SCHEMA_V1: &str = "aspen.canonical-world-head-claim.v1";

/// Canonical Preserves record label for world-mesh replication receipts.
pub const WORLD_MESH_RECEIPT_RECORD: &str = "molten-world-mesh-replication-receipt-v1";

/// Domain-separation context for canonical world-mesh replication receipt digests.
pub const WORLD_MESH_DOMAIN_V1: &str = "aspen.world-mesh-replication.v1";

/// Domain-separation context for linearizable head claim digests.
pub const WORLD_MESH_HEAD_DOMAIN_V1: &str = "aspen.canonical-world-head-claim.v1";

/// Minimum distinct Raft quorum members required to anchor a linearizable head.
pub const MIN_RAFT_QUORUM_NODES: usize = 3;

/// Maximum Raft quorum members admitted in one head anchor.
pub const MAX_QUORUM_NODES: usize = 64;

/// Maximum replicated world artifacts admitted in one mesh replication batch.
pub const MAX_MESH_ARTIFACTS: usize = 1024;

/// Maximum parent links per replicated world artifact.
pub const MAX_ARTIFACT_PARENTS: usize = 32;

/// Maximum local inventory digests considered for Prolly subtree early cutoff.
pub const MAX_LOCAL_INVENTORY_DIGESTS: usize = 4096;

/// Maximum byte length for world, branch, schema, or Raft node identifiers.
pub const MAX_IDENTIFIER_BYTES: usize = 128;
