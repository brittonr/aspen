//! Snapshot restoration, committed log replay, and compacted term-fence recovery.

use molten_raft_core::identity::ReplicaIdentity as _;

use crate::member::RaftStateMachine;

pub(super) struct StateMachineRestoreInput<'a> {
    pub(super) identity: &'a crate::naming::ClusterNodeIdentity,
    pub(super) replica: &'a molten_raft_core::model::ReplicaState,
    pub(super) store: &'a crate::storage::RedbLogStore,
    pub(super) payloads: &'a std::collections::BTreeMap<String, Vec<u8>>,
    pub(super) state_machine: &'a std::sync::Arc<dyn RaftStateMachine>,
}

pub(super) fn replay_recovered_state_machine(
    input: &StateMachineRestoreInput<'_>,
    term_fence: &mut Option<crate::member::TermFence>,
    highest_fencing_token: &mut u64,
) -> Result<(), crate::member::NodeError> {
    let StateMachineRestoreInput {
        identity,
        replica,
        store,
        payloads,
        state_machine,
    } = *input;
    // Restore recovered snapshot on demand (dropping bytes immediately) and replay
    // any committed log suffix above it into the state machine.
    let mut restored_through = 0_u64;
    if let Some(snap) = &replica.snapshot {
        let bytes = store.load_snapshot_bytes()?.ok_or_else(|| {
            crate::member::NodeError::Storage("missing persisted snapshot bytes for recovered snapshot".to_owned())
        })?;
        let boundary = molten_raft_core::model::LogPosition {
            index: snap.last_included_index,
            term: snap.last_included_term,
        };
        state_machine.install_snapshot(boundary, &bytes).map_err(crate::member::NodeError::Apply)?;
        restore_snapshot_fence(identity, snap, replica.current_term, term_fence, highest_fencing_token);
        restored_through = snap.last_included_index;
    }
    let mut replay_term_fence = term_fence.clone();
    for entry in replica.log.iter().filter(|e| e.index > restored_through && e.index <= replica.commit_index) {
        let entry_pos = molten_raft_core::model::LogPosition {
            index: entry.index,
            term: entry.term,
        };
        if entry.is_leader_noop() {
            if let Ok(token) = crate::member::compute_fencing_token(entry_pos)
                && let Ok(entry_ref) = identity.entry_ref(entry)
            {
                *highest_fencing_token = (*highest_fencing_token).max(token);
                replay_term_fence = Some(crate::member::TermFence {
                    term: entry.term,
                    term_start_index: entry.index,
                    token,
                    commit_receipt_ref: entry_ref,
                });
            }
            continue;
        }
        let fence = replay_term_fence
            .as_ref()
            .filter(|f| f.term == entry.term)
            .map(|f| f.token)
            .map_or_else(|| crate::member::compute_fencing_token(entry_pos), Ok)?;
        let Some(bytes) = payloads.get(&entry.command_ref) else {
            return Err(crate::member::NodeError::Storage(format!(
                "missing recovered payload for entry {} ({})",
                entry.index, entry.command_ref
            )));
        };
        let meta = crate::member::ApplyMetadata {
            log_index: entry.index,
            term: entry.term,
            fencing_token: fence,
        };
        let _ = state_machine.apply(meta, bytes).map_err(crate::member::NodeError::Apply)?;
    }
    if term_fence.is_none() {
        *term_fence = replay_term_fence;
    }
    debug_assert!(replica.snapshot.as_ref().is_none_or(|snap| restored_through == snap.last_included_index));
    debug_assert!(
        term_fence.is_some() || replica.log.iter().all(|e| !e.is_leader_noop() || e.index > replica.commit_index)
    );
    Ok(())
}

/// Populate `term_fence` and advance `highest_fencing_token` monotonically when restoring an
/// application snapshot whose covered log prefix compacts the leader's term-start no-op entry.
pub(in crate::member) fn restore_snapshot_fence(
    identity: &crate::naming::ClusterNodeIdentity,
    snapshot: &molten_raft_core::model::ReplicaSnapshot,
    current_term: u64,
    term_fence: &mut Option<crate::member::TermFence>,
    highest_fencing_token: &mut u64,
) {
    if let Some(existing) = term_fence.as_ref()
        && existing.term == snapshot.last_included_term
    {
        if existing.token > *highest_fencing_token {
            *highest_fencing_token = existing.token;
        }
        return;
    }

    // Index 1 is always the first elected leader's term-start no-op entry, and term 1 can only
    // start at index 1 because term 0 never appends log entries.
    let is_exact_term_start_at_one = snapshot.last_included_index == 1 || snapshot.last_included_term == 1;
    let term_start_index = if is_exact_term_start_at_one {
        1
    } else {
        snapshot.last_included_index
    };
    let Ok(token) = crate::member::compute_fencing_token(molten_raft_core::model::LogPosition {
        index: term_start_index,
        term: snapshot.last_included_term,
    }) else {
        return;
    };
    debug_assert!(term_start_index >= 1 || snapshot.last_included_index == 0);
    if token > *highest_fencing_token {
        *highest_fencing_token = token;
    }
    debug_assert!(*highest_fencing_token >= token);
    if snapshot.last_included_term == current_term
        && term_fence.as_ref().is_none_or(|existing| existing.term < snapshot.last_included_term)
    {
        let commit_receipt_ref = if is_exact_term_start_at_one {
            let noop = molten_raft_core::model::ReplicatedEntry::leader_noop(molten_raft_core::model::LogPosition {
                index: 1,
                term: snapshot.last_included_term,
            });
            identity.entry_ref(&noop).unwrap_or_else(|_| snapshot.snapshot_ref.clone())
        } else {
            snapshot.snapshot_ref.clone()
        };
        *term_fence = Some(crate::member::TermFence {
            term: snapshot.last_included_term,
            term_start_index,
            token,
            commit_receipt_ref,
        });
    }
}
