//! Atomic multi-operation Raft [`DurableStepBatch`] group-commit batching over Redb.

// r[impl molten.consensus.raft_group_commit_and_pipelined_fanout]

use crate::adapters::*;

/// Explicit durability classification for a consensus step.
///
/// Volatile `PreVote` rounds MUST NEVER be persisted to durable storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ConsensusRoundPersistence {
    DurableStep,
    VolatilePreVote,
}

/// Owned atomic multi-operation batch for committing one Raft consensus step (or a bounded
/// coalesced group of concurrent steps) in a single `MachineLoss` Redb write transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableStepBatch {
    pub round_durability: ConsensusRoundPersistence,
    pub hard_state: Option<DurableHardState>,
    pub appends: Vec<AppendRequest>,
    pub ordered_batch: Option<AtomicBatchRequest>,
    pub snapshot: Option<(SnapshotRequest, Vec<u8>)>,
    pub durability: DurabilityLevel,
}

impl DurableStepBatch {
    /// Returns whether the batch carries no durable operations at all.
    pub fn is_empty(&self) -> bool {
        self.hard_state.is_none() && self.appends.is_empty() && self.ordered_batch.is_none() && self.snapshot.is_none()
    }
}

/// Coalesces multiple concurrent [`DurableStepBatch`] proposals into a single bounded
/// [`DurableStepBatch`] for single-fsync group commit, failing closed on empty input, volatile
/// pre-vote rounds, conflicting term/vote/fencing/commit transitions, or bound overflow.
pub fn coalesce_step_batches(batches: &[DurableStepBatch]) -> molten_node_host::error::Result<DurableStepBatch> {
    if batches.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "cannot coalesce an empty list of durable step batches",
        ));
    }
    let total_appends = count_coalesced_appends(batches)?;
    let append_cap = usize::try_from(total_appends)
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("coalesced append capacity exceeds usize"))?;
    let mut merged_hard_state: Option<DurableHardState> = None;
    let mut merged_appends = Vec::with_capacity(append_cap);
    let mut merged_ordered: Option<AtomicBatchRequest> = None;
    let mut merged_snapshot: Option<(SnapshotRequest, Vec<u8>)> = None;

    for batch in batches {
        validate_durable_step_batch(batch)?;
        if let Some(ref next_hs) = batch.hard_state {
            super::bounds::check_hard_state_advance(merged_hard_state.as_ref(), next_hs)?;
            merged_hard_state = Some(next_hs.clone());
        }
        merged_appends.extend(batch.appends.iter().cloned());
        if let Some(ref ordered) = batch.ordered_batch {
            merge_ordered(&mut merged_ordered, ordered)?;
        }
        if let Some(ref snap) = batch.snapshot {
            if merged_snapshot.is_some() {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "coalesced durable step batch supports at most one snapshot per transaction",
                ));
            }
            merged_snapshot = Some(snap.clone());
        }
    }

    let combined = DurableStepBatch {
        round_durability: ConsensusRoundPersistence::DurableStep,
        hard_state: merged_hard_state,
        appends: merged_appends,
        ordered_batch: merged_ordered,
        snapshot: merged_snapshot,
        durability: DurabilityLevel::MachineLoss,
    };
    validate_durable_step_batch(&combined)?;
    debug_assert!(!combined.is_empty());
    debug_assert_eq!(combined.appends.len(), append_cap);
    Ok(combined)
}

/// Atomically persists one validated [`DurableStepBatch`] in a single `MachineLoss` Redb
/// write transaction (1 fsync), refusing empty, oversized, corrupt, or volatile `PreVote`
/// batches fail-closed before touching disk.
// r[impl molten.consensus.raft_group_commit_and_pipelined_fanout]
pub(super) fn commit_step_batch(
    adapter: &mut RedbDurableStateAdapter,
    batch: &DurableStepBatch,
) -> molten_node_host::error::Result<GroupCommitReceipt> {
    validate_durable_step_batch(batch)?;
    if let Some(ref next_hs) = batch.hard_state {
        let prior = adapter.read_hard_state()?;
        super::bounds::check_hard_state_advance(prior.as_ref(), next_hs)?;
    }
    let snapshot_ref = batch.snapshot.as_ref().map(|(req, bytes)| (req, bytes.as_slice()));
    let group = GroupCommitBatch {
        hard_state: batch.hard_state.as_ref(),
        appends: &batch.appends,
        ordered_batch: batch.ordered_batch.as_ref(),
        snapshot: snapshot_ref,
        durability: batch.durability,
    };
    adapter.commit_batch(&group)
}

/// Coalesces a bounded group of concurrent [`DurableStepBatch`] proposals and commits them
/// atomically in one single `MachineLoss` Redb write transaction.
// r[impl molten.consensus.raft_group_commit_and_pipelined_fanout]
pub(super) fn commit_coalesced_steps(
    adapter: &mut RedbDurableStateAdapter,
    batches: &[DurableStepBatch],
) -> molten_node_host::error::Result<GroupCommitReceipt> {
    let coalesced = coalesce_step_batches(batches)?;
    commit_step_batch(adapter, &coalesced)
}

fn count_coalesced_appends(batches: &[DurableStepBatch]) -> molten_node_host::error::Result<u32> {
    let mut total: u32 = 0;
    for batch in batches {
        let batch_len = u32::try_from(batch.appends.len())
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("coalesced append count exceeds u32"))?;
        total = total
            .checked_add(batch_len)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("coalesced append count overflow"))?;
        if total > MAX_DURABLE_STEP_APPENDS {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "coalesced durable step batch appends {total} exceed bound {MAX_DURABLE_STEP_APPENDS}"
            )));
        }
    }
    Ok(total)
}

fn merge_ordered(
    target: &mut Option<AtomicBatchRequest>,
    incoming: &AtomicBatchRequest,
) -> molten_node_host::error::Result<()> {
    match target {
        None => {
            *target = Some(incoming.clone());
            Ok(())
        }
        Some(existing) => {
            if existing.domain != incoming.domain || existing.generation != incoming.generation {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "coalesced ordered batches must share atomicity domain and generation",
                ));
            }
            let combined_len = existing.mutations.len().checked_add(incoming.mutations.len()).ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness("coalesced mutation count overflow")
            })?;
            let combined_u32 = u32::try_from(combined_len).map_err(|_| {
                molten_node_host::error::Failure::invalid_harness("coalesced mutation count exceeds u32")
            })?;
            if combined_u32 > MAX_DURABLE_STEP_MUTATIONS {
                return Err(molten_node_host::error::Failure::invalid_harness(format!(
                    "coalesced ordered mutations {combined_u32} exceed bound {MAX_DURABLE_STEP_MUTATIONS}"
                )));
            }
            existing.mutations.reserve(incoming.mutations.len());
            existing.mutations.extend(incoming.mutations.iter().cloned());
            Ok(())
        }
    }
}
