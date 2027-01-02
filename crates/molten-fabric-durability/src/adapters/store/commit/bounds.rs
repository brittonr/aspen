//! Fail-closed validation for atomic [`DurableStepBatch`] group-commit batches.

// r[impl molten.consensus.raft_group_commit_and_pipelined_fanout]

use crate::adapters::*;

/// Maximum log append operations accepted in one atomic [`DurableStepBatch`].
pub const MAX_DURABLE_STEP_APPENDS: u32 = 256;
/// Maximum ordered key-value mutations accepted in one atomic [`DurableStepBatch`].
pub const MAX_DURABLE_STEP_MUTATIONS: u32 = 256;
/// Maximum aggregate payload bytes accepted in one atomic [`DurableStepBatch`] (16 MiB).
pub const MAX_DURABLE_STEP_BYTES: u64 = 16 * 1024 * 1024;

/// Validates a [`DurableStepBatch`] fail-closed before opening any Redb write transaction.
pub fn validate_durable_step_batch(batch: &DurableStepBatch) -> molten_node_host::error::Result<()> {
    match batch.round_durability {
        ConsensusRoundPersistence::DurableStep => {}
        ConsensusRoundPersistence::VolatilePreVote => {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "volatile pre-vote rounds must never be persisted in a durable step batch",
            ));
        }
    }
    if batch.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "durable step batch must contain at least one operation",
        ));
    }
    if batch.durability != DurabilityLevel::MachineLoss {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "durable step batch requires MachineLoss durability",
        ));
    }
    if let Some(ref hs) = batch.hard_state
        && hs.voted_for.as_deref() == Some("")
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "durable step batch hard_state voted_for must not be empty",
        ));
    }
    let append_bytes = check_appends(&batch.appends)?;
    let ordered_bytes = match batch.ordered_batch {
        Some(ref ordered) => check_ordered(ordered)?,
        None => 0,
    };
    let snap_bytes = match batch.snapshot {
        Some((ref req, ref bytes)) => check_snapshot(req, bytes)?,
        None => 0,
    };
    let total_bytes = append_bytes
        .checked_add(ordered_bytes)
        .and_then(|sum| sum.checked_add(snap_bytes))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("durable step batch size overflow"))?;
    if total_bytes > MAX_DURABLE_STEP_BYTES {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "durable step batch payload size {total_bytes} exceeds bound {MAX_DURABLE_STEP_BYTES}"
        )));
    }
    debug_assert!(!batch.is_empty());
    debug_assert!(total_bytes <= MAX_DURABLE_STEP_BYTES);
    Ok(())
}

pub(super) fn check_hard_state_advance(
    existing: Option<&DurableHardState>,
    next: &DurableHardState,
) -> molten_node_host::error::Result<()> {
    super::validate_hard_state_monotonicity(existing, next)?;
    if let Some(prev) = existing
        && next.commit_index < prev.commit_index
    {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "Raft safety violation: commit_index regression {} -> {}",
            prev.commit_index, next.commit_index
        )));
    }
    Ok(())
}

fn check_appends(appends: &[AppendRequest]) -> molten_node_host::error::Result<u64> {
    let count = u32::try_from(appends.len()).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("durable step batch append count exceeds u32")
    })?;
    if count > MAX_DURABLE_STEP_APPENDS {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "durable step batch append count {count} exceeds bound {MAX_DURABLE_STEP_APPENDS}"
        )));
    }
    let mut total: u64 = 0;
    for append in appends {
        if append.durability != DurabilityLevel::MachineLoss {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "durable step batch append requires MachineLoss durability",
            ));
        }
        if blake3_ref(&append.value) != append.value_ref {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "corrupt durable step batch: append value_ref does not match payload digest",
            ));
        }
        let len_u64 = u64::try_from(append.value.len())
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("append payload size does not fit u64"))?;
        total = total
            .checked_add(len_u64)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("durable step batch size overflow"))?;
    }
    debug_assert!(count <= MAX_DURABLE_STEP_APPENDS);
    debug_assert!(appends.iter().all(|append| append.durability == DurabilityLevel::MachineLoss));
    Ok(total)
}

fn check_ordered(ordered: &AtomicBatchRequest) -> molten_node_host::error::Result<u64> {
    if ordered.mutations.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "corrupt durable step batch: ordered_batch mutations must not be empty",
        ));
    }
    let count = u32::try_from(ordered.mutations.len()).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("durable step batch mutation count exceeds u32")
    })?;
    if count > MAX_DURABLE_STEP_MUTATIONS {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "durable step batch mutation count {count} exceeds bound {MAX_DURABLE_STEP_MUTATIONS}"
        )));
    }
    let mut total: u64 = 0;
    for mutation in &ordered.mutations {
        let entry_bytes = match mutation {
            OrderedMutation::Put {
                key, value, value_ref, ..
            } => {
                if blake3_ref(value) != *value_ref {
                    return Err(molten_node_host::error::Failure::invalid_harness(
                        "corrupt durable step batch: ordered Put value_ref does not match value digest",
                    ));
                }
                u64::try_from(key.len())
                    .ok()
                    .and_then(|k| u64::try_from(value.len()).ok().and_then(|v| k.checked_add(v)))
                    .ok_or_else(|| {
                        molten_node_host::error::Failure::invalid_harness("ordered mutation size overflow")
                    })?
            }
            OrderedMutation::Delete { key, .. } => u64::try_from(key.len())
                .map_err(|_| molten_node_host::error::Failure::invalid_harness("ordered delete key size overflow"))?,
        };
        total = total
            .checked_add(entry_bytes)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("durable step batch size overflow"))?;
    }
    debug_assert!(!ordered.mutations.is_empty());
    debug_assert!(count <= MAX_DURABLE_STEP_MUTATIONS);
    Ok(total)
}

fn check_snapshot(req: &SnapshotRequest, bytes: &[u8]) -> molten_node_host::error::Result<u64> {
    if blake3_ref(bytes) != req.content_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "corrupt durable step batch: snapshot content_ref does not match payload digest",
        ));
    }
    u64::try_from(bytes.len())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("snapshot payload size does not fit u64"))
}
