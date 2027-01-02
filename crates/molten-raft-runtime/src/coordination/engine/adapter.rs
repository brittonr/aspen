//! Thread-safe [`crate::member::RaftStateMachine`] wrapper for
//! [`super::ReplicatedCoordinationMachine`].
// r[impl molten.coordination.replicated_raft_backend]

use crate::member::RaftStateMachine;

/// Thread-safe [`RaftStateMachine`] adapter wrapping [`super::ReplicatedCoordinationMachine`].
// r[impl molten.coordination.replicated_raft_backend]
#[derive(Debug, Default)]
pub struct ReplicatedCoordinationStateMachine {
    inner: std::sync::Mutex<super::ReplicatedCoordinationMachine>,
}

impl ReplicatedCoordinationStateMachine {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: std::sync::Mutex::new(super::ReplicatedCoordinationMachine::new()),
        }
    }

    pub fn snapshot_view(&self) -> Result<crate::coordination::CoordinationSnapshotView, String> {
        let guard = self.inner.lock().map_err(|_| "coordination state lock poisoned".to_owned())?;
        Ok(guard.snapshot_view())
    }
}

impl RaftStateMachine for ReplicatedCoordinationStateMachine {
    fn apply(&self, meta: crate::member::ApplyMetadata, payload: &[u8]) -> Result<Vec<u8>, String> {
        let cmd: crate::coordination::CoordinationCommand =
            serde_json::from_slice(payload).map_err(|err| format!("decode coordination command: {err}"))?;
        let mut guard = self.inner.lock().map_err(|_| "coordination state lock poisoned".to_owned())?;
        let applied = guard.apply_committed(
            molten_raft_core::model::LogPosition {
                index: meta.log_index,
                term: meta.term,
            },
            cmd,
        );
        serde_json::to_vec(&applied).map_err(|err| format!("encode coordination outcome: {err}"))
    }

    fn create_snapshot(&self) -> Result<Vec<u8>, String> {
        let guard = self.inner.lock().map_err(|_| "coordination state lock poisoned".to_owned())?;
        guard.encode_snapshot()
    }

    fn install_snapshot(&self, _boundary: molten_raft_core::model::LogPosition, bytes: &[u8]) -> Result<(), String> {
        let restored = super::ReplicatedCoordinationMachine::decode_snapshot(bytes)?;
        let mut guard = self.inner.lock().map_err(|_| "coordination state lock poisoned".to_owned())?;
        *guard = restored;
        Ok(())
    }
}
