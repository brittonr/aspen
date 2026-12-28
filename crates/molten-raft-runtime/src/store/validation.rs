//! Fail-closed monotonicity and content-hash validators for Redb Raft writes.

use std::collections::BTreeMap;

use molten_raft_core::model::ReplicatedEntry;
use redb::ReadableTable;

use super::KEY_HARD_STATE;
use super::PersistedHardState;
use crate::identity::content_ref_bytes;
use crate::node::RuntimeError;

pub(super) fn validate_log_batch(
    entries: &[ReplicatedEntry],
    payloads: &BTreeMap<String, Vec<u8>>,
) -> Result<(), RuntimeError> {
    let mut prev_index: Option<u64> = None;
    let mut prev_term: Option<u64> = None;
    for entry in entries {
        if entry.index == 0 || entry.term == 0 {
            return Err(RuntimeError::Storage(format!(
                "invalid log entry with zero index/term: index={} term={}",
                entry.index, entry.term
            )));
        }
        if let Some(prev) = prev_index
            && entry.index <= prev
        {
            return Err(RuntimeError::Storage(format!(
                "non-monotonic log batch index: {} followed by {}",
                prev, entry.index
            )));
        }
        if let Some(prev_t) = prev_term
            && entry.term < prev_t
        {
            return Err(RuntimeError::Storage(format!(
                "non-monotonic log batch term at index {}: {} followed by {}",
                entry.index, prev_t, entry.term
            )));
        }
        if !entry.is_leader_noop()
            && let Some(bytes) = payloads.get(&entry.command_ref)
        {
            let actual = content_ref_bytes(bytes);
            if actual != entry.command_ref {
                return Err(RuntimeError::Storage(format!(
                    "tampered command payload for index {}: expected {}, got {}",
                    entry.index, entry.command_ref, actual
                )));
            }
        }
        prev_index = Some(entry.index);
        prev_term = Some(entry.term);
    }
    Ok(())
}

pub(super) fn validate_term_monotonicity(
    meta: &redb::Table<'_, &str, &[u8]>,
    next: &PersistedHardState,
) -> Result<(), RuntimeError> {
    let Some(existing_guard) = meta
        .get(KEY_HARD_STATE)
        .map_err(|error| RuntimeError::Storage(format!("read existing hard_state: {error}")))?
    else {
        return Ok(());
    };
    let existing: PersistedHardState = serde_json::from_slice(existing_guard.value())
        .map_err(|error| RuntimeError::Storage(format!("decode existing hard_state: {error}")))?;

    if next.current_term < existing.current_term {
        return Err(RuntimeError::Storage(format!(
            "TermFence violation: non-monotonic term regression from {} to {}",
            existing.current_term, next.current_term
        )));
    }
    Ok(())
}

pub(super) fn validate_hard_state_monotonicity(
    meta: &redb::Table<'_, &str, &[u8]>,
    next: &PersistedHardState,
) -> Result<(), RuntimeError> {
    let Some(existing_guard) = meta
        .get(KEY_HARD_STATE)
        .map_err(|error| RuntimeError::Storage(format!("read existing hard_state: {error}")))?
    else {
        return Ok(());
    };
    let existing: PersistedHardState = serde_json::from_slice(existing_guard.value())
        .map_err(|error| RuntimeError::Storage(format!("decode existing hard_state: {error}")))?;

    if next.current_term < existing.current_term {
        return Err(RuntimeError::Storage(format!(
            "TermFence violation: non-monotonic term regression from {} to {}",
            existing.current_term, next.current_term
        )));
    }
    if next.current_term == existing.current_term
        && let Some(ref prior_vote) = existing.voted_for
        && next.voted_for.as_ref() != Some(prior_vote)
    {
        return Err(RuntimeError::Storage(format!(
            "Raft §5.2 violation: conflicting voted_for change in term {} ({:?} -> {:?})",
            next.current_term, existing.voted_for, next.voted_for
        )));
    }
    if next.highest_fencing_token < existing.highest_fencing_token {
        return Err(RuntimeError::Storage(format!(
            "TermFence violation: fencing token regression from {} to {}",
            existing.highest_fencing_token, next.highest_fencing_token
        )));
    }
    if next.current_term == existing.current_term
        && let (Some(prev_tok), Some(next_tok)) = (existing.term_fencing_token, next.term_fencing_token)
        && next_tok < prev_tok
    {
        return Err(RuntimeError::Storage(format!(
            "TermFence violation: term fencing token regression in term {} from {prev_tok} to {next_tok}",
            next.current_term
        )));
    }
    Ok(())
}
