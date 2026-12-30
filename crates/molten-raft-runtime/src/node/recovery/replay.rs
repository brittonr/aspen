//! Snapshot restoration, committed log replay, and compacted term-fence recovery.

use std::collections::BTreeMap;
use std::sync::Arc;

use molten_raft_core::identity::ReplicaIdentity as _;
use molten_raft_core::model::ReplicaSnapshot;
use molten_raft_core::model::ReplicaState;
use molten_raft_core::model::ReplicatedEntry;

use crate::identity::MoltenRaftIdentity;
use crate::node::RaftStateMachine;
use crate::node::RuntimeError;
use crate::node::TermFence;
use crate::node::compute_fencing_token;
use crate::store::RedbRaftStore;

pub(super) struct StateMachineRestoreInput<'a> {
    pub(super) identity: &'a MoltenRaftIdentity,
    pub(super) replica: &'a ReplicaState,
    pub(super) store: &'a RedbRaftStore,
    pub(super) payloads: &'a BTreeMap<String, Vec<u8>>,
    pub(super) state_machine: &'a Arc<dyn RaftStateMachine>,
}

pub(super) fn replay_recovered_state_machine(
    input: &StateMachineRestoreInput<'_>,
    term_fence: &mut Option<TermFence>,
    highest_fencing_token: &mut u64,
) -> Result<(), RuntimeError> {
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
            RuntimeError::Storage("missing persisted snapshot bytes for recovered snapshot".to_owned())
        })?;
        state_machine
            .install_snapshot(snap.last_included_index, snap.last_included_term, &bytes)
            .map_err(RuntimeError::Apply)?;
        restore_snapshot_fence(identity, snap, replica.current_term, term_fence, highest_fencing_token);
        restored_through = snap.last_included_index;
    }
    let mut replay_term_fence = term_fence.clone();
    for entry in &replica.log {
        if entry.index <= restored_through || entry.index > replica.commit_index {
            continue;
        }
        if entry.is_leader_noop() {
            if let Ok(token) = compute_fencing_token(entry.term, entry.index)
                && let Ok(entry_ref) = identity.entry_ref(entry)
            {
                *highest_fencing_token = (*highest_fencing_token).max(token);
                replay_term_fence = Some(TermFence {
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
            .map_or_else(|| compute_fencing_token(entry.term, entry.index), Ok)?;
        let Some(bytes) = payloads.get(&entry.command_ref) else {
            return Err(RuntimeError::Storage(format!(
                "missing recovered payload for entry {} ({})",
                entry.index, entry.command_ref
            )));
        };
        let _ = state_machine.apply(entry.index, entry.term, fence, bytes).map_err(RuntimeError::Apply)?;
    }
    if term_fence.is_none() {
        *term_fence = replay_term_fence;
    }
    Ok(())
}

/// Populate `term_fence` and advance `highest_fencing_token` monotonically when restoring an
/// application snapshot whose covered log prefix compacts the leader's term-start no-op entry.
pub(in crate::node) fn restore_snapshot_fence(
    identity: &MoltenRaftIdentity,
    snapshot: &ReplicaSnapshot,
    current_term: u64,
    term_fence: &mut Option<TermFence>,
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
    let Ok(token) = compute_fencing_token(snapshot.last_included_term, term_start_index) else {
        return;
    };
    if token > *highest_fencing_token {
        *highest_fencing_token = token;
    }
    if snapshot.last_included_term == current_term
        && term_fence.as_ref().is_none_or(|existing| existing.term < snapshot.last_included_term)
    {
        let commit_receipt_ref = if is_exact_term_start_at_one {
            let noop = ReplicatedEntry::leader_noop(1, snapshot.last_included_term);
            identity.entry_ref(&noop).unwrap_or_else(|_| snapshot.snapshot_ref.clone())
        } else {
            snapshot.snapshot_ref.clone()
        };
        *term_fence = Some(TermFence {
            term: snapshot.last_included_term,
            term_start_index,
            token,
            commit_receipt_ref,
        });
    }
}
