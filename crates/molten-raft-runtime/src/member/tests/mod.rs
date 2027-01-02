mod harness;
mod safety;

use molten_raft_core::identity::ReplicaIdentity as _;

fn snapshot_at(position: molten_raft_core::model::LogPosition) -> molten_raft_core::model::ReplicaSnapshot {
    let molten_raft_core::model::LogPosition { index, term } = position;
    molten_raft_core::model::ReplicaSnapshot {
        snapshot_ref: crate::naming::labeled_ref(crate::naming::RefDomain("snapshot"), &format!("{term}:{index}")),
        group_binding_ref: crate::naming::labeled_ref(crate::naming::RefDomain("group"), "test"),
        membership_ref: crate::naming::labeled_ref(crate::naming::RefDomain("membership"), "test"),
        config_epoch: 1,
        fencing_epoch: 1,
        last_included_index: index,
        last_included_term: term,
        application_state_ref: crate::naming::labeled_ref(crate::naming::RefDomain("app"), &format!("{term}:{index}")),
        completed_requests: std::collections::BTreeMap::new(),
    }
}

#[test]
fn restore_snapshot_fence_populates_exact_noop_fence_for_genesis_snapshot() -> Result<(), String> {
    let identity = crate::naming::ClusterNodeIdentity;
    let pos = molten_raft_core::model::LogPosition { index: 1, term: 3 };
    let snap = snapshot_at(pos);
    let mut term_fence = None;
    let mut highest = 0;

    super::recovery::apply::restore_snapshot_fence(&identity, &snap, 3, &mut term_fence, &mut highest);

    let expected_token = super::compute_fencing_token(pos).map_err(|err| err.to_string())?;
    let expected_ref = identity
        .entry_ref(&molten_raft_core::model::ReplicatedEntry::leader_noop(pos))
        .map_err(|err| format!("{err:?}"))?;
    assert_eq!(highest, expected_token);
    assert_eq!(
        term_fence,
        Some(super::TermFence {
            term: 3,
            term_start_index: 1,
            token: expected_token,
            commit_receipt_ref: expected_ref,
        })
    );
    Ok(())
}

#[test]
fn restore_snapshot_fence_resolves_term_one_snapshot_past_index_one() -> Result<(), String> {
    let identity = crate::naming::ClusterNodeIdentity;
    let snap = snapshot_at(molten_raft_core::model::LogPosition { index: 7, term: 1 });
    let mut term_fence = None;
    let mut highest = 0;

    super::recovery::apply::restore_snapshot_fence(&identity, &snap, 1, &mut term_fence, &mut highest);

    let noop_pos = molten_raft_core::model::LogPosition { index: 1, term: 1 };
    let expected_token = super::compute_fencing_token(noop_pos).map_err(|err| err.to_string())?;
    let expected_ref = identity
        .entry_ref(&molten_raft_core::model::ReplicatedEntry::leader_noop(noop_pos))
        .map_err(|err| format!("{err:?}"))?;
    assert_eq!(highest, expected_token);
    assert_eq!(
        term_fence,
        Some(super::TermFence {
            term: 1,
            term_start_index: 1,
            token: expected_token,
            commit_receipt_ref: expected_ref,
        })
    );
    Ok(())
}

#[test]
fn restore_snapshot_fence_preserves_existing_same_term_fence_without_inflating_highest() -> Result<(), String> {
    let identity = crate::naming::ClusterNodeIdentity;
    let pos = molten_raft_core::model::LogPosition { index: 6, term: 2 };
    let existing_token = super::compute_fencing_token(pos).map_err(|err| err.to_string())?;
    let existing_ref = identity
        .entry_ref(&molten_raft_core::model::ReplicatedEntry::leader_noop(pos))
        .map_err(|err| format!("{err:?}"))?;
    let existing = super::TermFence {
        term: 2,
        term_start_index: 6,
        token: existing_token,
        commit_receipt_ref: existing_ref,
    };
    let mut term_fence = Some(existing.clone());
    let mut highest = existing_token;

    let later = snapshot_at(molten_raft_core::model::LogPosition { index: 12, term: 2 });
    super::recovery::apply::restore_snapshot_fence(&identity, &later, 2, &mut term_fence, &mut highest);

    assert_eq!(term_fence, Some(existing));
    assert_eq!(highest, existing_token);
    Ok(())
}

#[test]
fn restore_snapshot_fence_older_term_raises_highest_without_setting_stale_current_fence() -> Result<(), String> {
    let identity = crate::naming::ClusterNodeIdentity;
    let mut term_fence = None;
    let mut highest = 0;

    let older = snapshot_at(molten_raft_core::model::LogPosition { index: 5, term: 1 });
    super::recovery::apply::restore_snapshot_fence(&identity, &older, 2, &mut term_fence, &mut highest);

    let expected_token = super::compute_fencing_token(molten_raft_core::model::LogPosition { index: 1, term: 1 })
        .map_err(|err| err.to_string())?;
    assert_eq!(highest, expected_token);
    assert!(term_fence.is_none());
    Ok(())
}

#[test]
fn restore_snapshot_fence_is_monotonic_for_non_genesis_higher_term_snapshot() -> Result<(), String> {
    let identity = crate::naming::ClusterNodeIdentity;
    let snap_pos = molten_raft_core::model::LogPosition { index: 10, term: 2 };
    let high_pos = molten_raft_core::model::LogPosition { index: 1, term: 3 };
    let snap = snapshot_at(snap_pos);
    let mut term_fence = None;
    let mut highest = super::compute_fencing_token(high_pos).map_err(|err| err.to_string())?;

    super::recovery::apply::restore_snapshot_fence(&identity, &snap, 2, &mut term_fence, &mut highest);

    let snap_token = super::compute_fencing_token(snap_pos).map_err(|err| err.to_string())?;
    assert_eq!(highest, super::compute_fencing_token(high_pos).map_err(|err| err.to_string())?);
    assert_eq!(
        term_fence,
        Some(super::TermFence {
            term: 2,
            term_start_index: 10,
            token: snap_token,
            commit_receipt_ref: snap.snapshot_ref,
        })
    );
    Ok(())
}

pub(super) struct FaultStoreRecords {
    pub(super) saved_hard_states: Vec<crate::storage::PersistedHardState>,
    pub(super) op_log: Vec<&'static str>,
}

pub(super) struct FaultStore {
    pub(super) fail_hard_state: std::sync::atomic::AtomicBool,
    pub(super) fail_persist_entries: std::sync::atomic::AtomicBool,
    pub(super) records: std::sync::Mutex<FaultStoreRecords>,
}

impl FaultStore {
    pub(super) fn new(fail_hard_state: bool) -> Self {
        Self {
            fail_hard_state: std::sync::atomic::AtomicBool::new(fail_hard_state),
            fail_persist_entries: std::sync::atomic::AtomicBool::new(false),
            records: std::sync::Mutex::new(FaultStoreRecords {
                saved_hard_states: Vec::new(),
                op_log: Vec::new(),
            }),
        }
    }

    pub(super) fn failing_entries() -> Self {
        Self {
            fail_hard_state: std::sync::atomic::AtomicBool::new(false),
            fail_persist_entries: std::sync::atomic::AtomicBool::new(true),
            records: std::sync::Mutex::new(FaultStoreRecords {
                saved_hard_states: Vec::new(),
                op_log: Vec::new(),
            }),
        }
    }
}

impl super::RaftStorageBackend for FaultStore {
    fn save_hard_state(&self, hard_state: &crate::storage::PersistedHardState) -> Result<(), super::NodeError> {
        if let Ok(mut guard) = self.records.lock() {
            guard.op_log.push("save_hard_state");
        }
        if self.fail_hard_state.load(std::sync::atomic::Ordering::Acquire) {
            return Err(super::NodeError::Storage("injected disk failure on save_hard_state".to_owned()));
        }
        if let Ok(mut guard) = self.records.lock() {
            guard.saved_hard_states.push(hard_state.clone());
        }
        Ok(())
    }

    fn persist_step_atomic(&self, batch: &crate::storage::LogStepBatch<'_>) -> Result<(), super::NodeError> {
        if batch.truncate_from.is_some() || !batch.entries.is_empty() {
            if let Ok(mut guard) = self.records.lock() {
                guard.op_log.push("persist_entries");
            }
            if self.fail_persist_entries.load(std::sync::atomic::Ordering::Acquire) {
                return Err(super::NodeError::Storage("injected disk failure on persist_entries".to_owned()));
            }
        }
        if batch.snapshot.is_some()
            && let Ok(mut guard) = self.records.lock()
        {
            guard.op_log.push("persist_snapshot");
        }
        if let Some(hard_state) = batch.hard_state {
            self.save_hard_state(hard_state)?;
        }
        Ok(())
    }

    fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, super::NodeError> {
        Ok(None)
    }

    fn load_genesis_seed(&self) -> Result<Option<crate::protocol::GenesisSeedPayload>, super::NodeError> {
        Ok(None)
    }

    fn save_genesis_seed(
        &self,
        _seed: &crate::protocol::GenesisSeedPayload,
        _hard_state: &crate::storage::PersistedHardState,
    ) -> Result<(), super::NodeError> {
        Ok(())
    }

    fn save_genesis_seed_parts(
        &self,
        _seed: crate::storage::GenesisSeedParts<'_>,
        _hard_state: &crate::storage::PersistedHardState,
    ) -> Result<(), super::NodeError> {
        Ok(())
    }
}

pub(super) struct RecordingTransport {
    sent: std::sync::Mutex<Vec<crate::protocol::WireFrame>>,
}

impl RecordingTransport {
    pub(super) fn new() -> Self {
        Self {
            sent: std::sync::Mutex::new(Vec::new()),
        }
    }

    pub(super) fn sent_count(&self) -> usize {
        self.sent.lock().map(|g| g.len()).unwrap_or(0)
    }
}

impl super::RaftTransportBackend for RecordingTransport {
    fn send(&self, frame: &crate::protocol::WireFrame) {
        if let Ok(mut guard) = self.sent.lock() {
            guard.push(frame.clone());
        }
    }
}

pub(super) struct FaultStateMachine {
    fail_at_index: Option<u64>,
    applied_indices: std::sync::Mutex<Vec<u64>>,
}

impl FaultStateMachine {
    pub(super) fn new(fail_at_index: Option<u64>) -> Self {
        Self {
            fail_at_index,
            applied_indices: std::sync::Mutex::new(Vec::new()),
        }
    }
}

impl super::RaftStateMachine for FaultStateMachine {
    fn apply(&self, meta: crate::member::ApplyMetadata, payload: &[u8]) -> Result<Vec<u8>, String> {
        let log_index = meta.log_index;
        if self.fail_at_index == Some(log_index) {
            return Err(format!("injected apply failure at index {log_index}"));
        }
        if let Ok(mut guard) = self.applied_indices.lock() {
            guard.push(log_index);
        }
        Ok(payload.to_vec())
    }

    fn create_snapshot(&self) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }

    fn install_snapshot(&self, _boundary: molten_raft_core::model::LogPosition, _bytes: &[u8]) -> Result<(), String> {
        Ok(())
    }
}
