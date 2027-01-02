//! Atomic single-transaction Redb group-commit batching for [`RedbDurableStateAdapter`].
//!
//! Commits hard-state (`current_term`, `voted_for`, `commit_index`, `fencing_token`), appended
//! durable log records, optional ordered key-value mutations, and optional verified snapshot
//! metadata in ONE single Redb write transaction (1 fsync), preserving W7 crash-safe ordering
//! (snapshot payload synchronized to disk before metadata/hard-state commit) and rejecting
//! non-monotonic term/fencing-token regressions fail-closed.

// r[impl molten.consensus.raft_group_commit_and_pipelined_fanout]

#[path = "commit/apply.rs"]
mod apply;
#[cfg(test)]
#[path = "commit/batchtests.rs"]
mod batchtests;
#[path = "commit/bounds.rs"]
mod bounds;
#[path = "commit/group.rs"]
mod group;
#[cfg(test)]
#[path = "commit/tests.rs"]
mod tests;

pub use self::bounds::MAX_DURABLE_STEP_APPENDS;
pub use self::bounds::MAX_DURABLE_STEP_BYTES;
pub use self::bounds::MAX_DURABLE_STEP_MUTATIONS;
pub use self::bounds::validate_durable_step_batch;
pub use self::group::ConsensusRoundPersistence;
pub use self::group::DurableStepBatch;
pub use self::group::coalesce_step_batches;
use crate::adapters::*;

/// Persisted Raft-compatible consensus hard state and monotonic fencing boundary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DurableHardState {
    pub current_term: u64,
    pub voted_for: Option<String>,
    pub commit_index: u64,
    pub fencing_token: u64,
}

/// One atomic group-commit batch combining log appends, ordered mutations, optional snapshot
/// publication, and consensus hard-state advancement in a single Redb write transaction.
#[derive(Debug, Clone)]
pub struct GroupCommitBatch<'a> {
    pub hard_state: Option<&'a DurableHardState>,
    pub appends: &'a [AppendRequest],
    pub ordered_batch: Option<&'a AtomicBatchRequest>,
    pub snapshot: Option<(&'a SnapshotRequest, &'a [u8])>,
    pub durability: DurabilityLevel,
}

/// Receipt emitted after a successful single-transaction group-commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupCommitReceipt {
    pub committed_log_records: usize,
    pub committed_ordered_mutations: usize,
    pub committed_snapshot_ref: Option<String>,
    pub hard_state: Option<DurableHardState>,
    pub redb_transactions: u64,
    pub transition: Option<TransitionEnvelope>,
}

fn encode_hard_state(state: &DurableHardState) -> molten_node_host::error::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    push_u64(&mut bytes, state.current_term);
    push_byte(&mut bytes, u8::from(state.voted_for.is_some()));
    if let Some(ref voted_for) = state.voted_for {
        push_blob(&mut bytes, voted_for.as_bytes())?;
    }
    push_u64(&mut bytes, state.commit_index);
    push_u64(&mut bytes, state.fencing_token);
    Ok(bytes)
}

fn decode_hard_state(bytes: &[u8]) -> molten_node_host::error::Result<DurableHardState> {
    let mut cursor = ByteCursor::new(bytes);
    let current_term = cursor.take_u64()?;
    let has_vote = decode_bool(cursor.take_byte()?)?;
    let voted_for = if has_vote { Some(cursor.take_string()?) } else { None };
    let commit_index = cursor.take_u64()?;
    let fencing_token = cursor.take_u64()?;
    cursor.finish()?;
    Ok(DurableHardState {
        current_term,
        voted_for,
        commit_index,
        fencing_token,
    })
}

fn validate_hard_state_monotonicity(
    existing: Option<&DurableHardState>,
    next: &DurableHardState,
) -> molten_node_host::error::Result<()> {
    let Some(prev) = existing else {
        return Ok(());
    };
    if next.current_term < prev.current_term {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "TermFence violation: non-monotonic term regression {} -> {}",
            prev.current_term, next.current_term
        )));
    }
    if next.current_term == prev.current_term
        && let Some(ref prior_vote) = prev.voted_for
        && next.voted_for.as_ref() != Some(prior_vote)
    {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "Raft safety violation: conflicting vote change in term {} ({:?} -> {:?})",
            next.current_term, prev.voted_for, next.voted_for
        )));
    }
    if next.fencing_token < prev.fencing_token {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "TermFence violation: fencing token regression {} -> {}",
            prev.fencing_token, next.fencing_token
        )));
    }
    debug_assert!(next.current_term >= prev.current_term);
    debug_assert!(next.fencing_token >= prev.fencing_token);
    Ok(())
}

impl RedbDurableStateAdapter {
    /// Read the currently persisted [`DurableHardState`], if any.
    pub fn read_hard_state(&self) -> molten_node_host::error::Result<Option<DurableHardState>> {
        self.admit(AdapterOperation::Read)?;
        let read = self.database.begin_read().map_err(adapter_error)?;
        let table = match read.open_table(HARD_STATE_TABLE) {
            Ok(table) => table,
            Err(redb::TableError::TableDoesNotExist(_)) => return Ok(None),
            Err(error) => return Err(adapter_error(error)),
        };
        let Some(guard) = table.get(HARD_STATE_KEY).map_err(adapter_error)? else {
            return Ok(None);
        };
        decode_hard_state(guard.value()).map(Some)
    }

    /// Commit log appends, ordered key-value mutations, optional verified snapshot metadata, and
    /// consensus hard state in **one single atomic Redb write transaction** (1 fsync total).
    pub fn commit_batch(
        &mut self,
        batch: &GroupCommitBatch<'_>,
    ) -> molten_node_host::error::Result<GroupCommitReceipt> {
        apply::commit_batch(self, batch)
    }

    /// Atomically persists one validated [`DurableStepBatch`] in a single `MachineLoss` Redb
    /// write transaction (1 fsync), refusing empty, oversized, corrupt, or volatile `PreVote`
    /// batches fail-closed before touching disk.
    // r[impl molten.consensus.raft_group_commit_and_pipelined_fanout]
    pub fn commit_step_batch(
        &mut self,
        batch: &DurableStepBatch,
    ) -> molten_node_host::error::Result<GroupCommitReceipt> {
        group::commit_step_batch(self, batch)
    }

    /// Coalesces a bounded group of concurrent [`DurableStepBatch`] proposals and commits them
    /// atomically in one single `MachineLoss` Redb write transaction.
    // r[impl molten.consensus.raft_group_commit_and_pipelined_fanout]
    pub fn commit_coalesced_steps(
        &mut self,
        batches: &[DurableStepBatch],
    ) -> molten_node_host::error::Result<GroupCommitReceipt> {
        group::commit_coalesced_steps(self, batches)
    }

    /// Alias for [`Self::commit_batch`] matching the atomic Raft step persistence name.
    pub fn persist_step_atomic(
        &mut self,
        batch: &GroupCommitBatch<'_>,
    ) -> molten_node_host::error::Result<GroupCommitReceipt> {
        self.commit_batch(batch)
    }
}
