const MAX_TRANSFER_CHUNKS_PER_BATCH: usize = 65_536;
/// Default maximum chunks coordinated in a single replication batch.
pub const DEFAULT_MAX_CHUNKS_PER_BATCH: usize = 4_096;
/// Default maximum peers coordinated in a single replication batch.
pub const DEFAULT_MAX_REPLICATION_PEERS: usize = 64;

/// Direction of a multi-peer content replication batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TransferDirection {
    Pull,
    Push,
}

/// Content-addressed chunk target for replication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkDescriptor {
    pub chunk_ref: String,
    pub expected_bytes: u64,
}

/// Bounded configuration for [`super::TransferCoordinatorState`] and
/// [`super::VerifiedReplicationRunner`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferPlanConfig {
    pub max_chunk_bytes: usize,
    pub max_chunks_per_batch: usize,
    pub max_peers: usize,
}

impl Default for TransferPlanConfig {
    fn default() -> Self {
        Self {
            max_chunk_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
            max_chunks_per_batch: DEFAULT_MAX_CHUNKS_PER_BATCH,
            max_peers: DEFAULT_MAX_REPLICATION_PEERS,
        }
    }
}

impl TransferPlanConfig {
    /// Validate configuration bounds fail-closed.
    pub fn validate(&self) -> crate::failures::Result<()> {
        if self.max_chunk_bytes == 0 || self.max_chunk_bytes > crate::blocks::DEFAULT_MAX_BLOB_BYTES {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "transfer max_chunk_bytes must be within 1..={}",
                crate::blocks::DEFAULT_MAX_BLOB_BYTES
            )));
        }
        if self.max_chunks_per_batch == 0 || self.max_chunks_per_batch > MAX_TRANSFER_CHUNKS_PER_BATCH {
            return Err(crate::failures::Failure::invalid_harness(
                "transfer max_chunks_per_batch must be within 1..=65536",
            ));
        }
        if self.max_peers == 0 || self.max_peers > 1_024 {
            return Err(crate::failures::Failure::invalid_harness("transfer max_peers must be within 1..=1024"));
        }
        Ok(())
    }
}

/// Declared chunk inventory of one remote peer (available chunks for Pull, or already-present
/// chunks on target peer for Push deduplication).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerChunkInventory {
    pub peer_id: String,
    pub available_chunks: std::collections::BTreeSet<String>,
}

/// Explicit reason why a received chunk was rejected by the coordinator state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferRejectionReason {
    InvalidChunkRef,
    UnexpectedChunk,
    DuplicateAlreadyCommitted,
    OversizedChunk,
    LengthMismatch,
    DigestMismatch,
}

/// Recorded rejection event for audit and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferRejection {
    pub peer_id: String,
    pub chunk_ref: String,
    pub reason: TransferRejectionReason,
}

/// Deterministic decision returned by [`super::TransferCoordinatorState`] transitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoordinatorDecision {
    CommitChunk {
        chunk_ref: String,
        from_peer: String,
    },
    RejectChunk {
        chunk_ref: String,
        from_peer: String,
        reason: TransferRejectionReason,
    },
    ReassignChunk {
        chunk_ref: String,
        next_peer: String,
    },
    UnrecoverableChunk {
        chunk_ref: String,
    },
}
