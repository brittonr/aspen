//! Internal driver command, telemetry container, election timeout seeding, and storage/transport
//! backend seam traits.

pub(super) enum DriverCommand {
    Propose {
        expected_fence: Option<(u64, u64)>,
        request_ref: String,
        payload: Vec<u8>,
        reply: tokio::sync::oneshot::Sender<Result<super::CommitOutcome, super::RuntimeError>>,
    },
    ReadIndex {
        request_ref: String,
        mode: molten_raft_core::model::ReadMode,
        reply: tokio::sync::oneshot::Sender<Result<super::ReadBarrierOutcome, super::RuntimeError>>,
    },
    TransferLeadership {
        target_id: String,
        reply: tokio::sync::oneshot::Sender<Result<(), super::RuntimeError>>,
    },
    Shutdown {
        ack: tokio::sync::oneshot::Sender<()>,
    },
}

pub(super) struct SharedTelemetry {
    pub(super) snapshot: std::sync::Mutex<super::RaftTelemetry>,
}

pub(super) struct PendingProposal {
    pub(super) term: u64,
    pub(super) log_index: u64,
    pub(super) reply: tokio::sync::oneshot::Sender<Result<super::CommitOutcome, super::RuntimeError>>,
}

pub(super) struct PendingRead {
    pub(super) term: u64,
    pub(super) reply: tokio::sync::oneshot::Sender<Result<super::ReadBarrierOutcome, super::RuntimeError>>,
}

pub(super) trait RaftStorageBackend {
    fn save_hard_state(&self, hard_state: &crate::storage::PersistedHardState) -> Result<(), super::RuntimeError>;
    fn persist_step_atomic(&self, batch: &crate::storage::RaftStepBatch<'_>) -> Result<(), super::RuntimeError>;
    fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, super::RuntimeError>;
    fn load_genesis_seed(&self) -> Result<Option<crate::protocol::GenesisSeedPayload>, super::RuntimeError>;
    fn save_genesis_seed(
        &self,
        seed: &crate::protocol::GenesisSeedPayload,
        hard_state: &crate::storage::PersistedHardState,
    ) -> Result<(), super::RuntimeError>;
    fn save_genesis_seed_parts(
        &self,
        snapshot_index: u64,
        snapshot_term: u64,
        application_state_ref: &str,
        bytes: &[u8],
        hard_state: &crate::storage::PersistedHardState,
    ) -> Result<(), super::RuntimeError>;
}

impl RaftStorageBackend for crate::storage::RedbRaftStore {
    fn save_hard_state(&self, hard_state: &crate::storage::PersistedHardState) -> Result<(), super::RuntimeError> {
        Self::save_hard_state(self, hard_state)
    }

    fn persist_step_atomic(&self, batch: &crate::storage::RaftStepBatch<'_>) -> Result<(), super::RuntimeError> {
        let _commits = Self::persist_step_atomic(self, batch)?;
        Ok(())
    }

    fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, super::RuntimeError> {
        Self::load_snapshot_bytes(self)
    }

    fn load_genesis_seed(&self) -> Result<Option<crate::protocol::GenesisSeedPayload>, super::RuntimeError> {
        Self::load_genesis_seed(self)
    }

    fn save_genesis_seed(
        &self,
        seed: &crate::protocol::GenesisSeedPayload,
        hard_state: &crate::storage::PersistedHardState,
    ) -> Result<(), super::RuntimeError> {
        Self::save_genesis_seed(self, seed, hard_state)
    }

    fn save_genesis_seed_parts(
        &self,
        snapshot_index: u64,
        snapshot_term: u64,
        application_state_ref: &str,
        bytes: &[u8],
        hard_state: &crate::storage::PersistedHardState,
    ) -> Result<(), super::RuntimeError> {
        Self::save_genesis_seed_parts(self, snapshot_index, snapshot_term, application_state_ref, bytes, hard_state)
    }
}

pub(super) trait RaftTransportBackend {
    fn send(&self, frame: &crate::protocol::RuntimeFrame);
}

impl RaftTransportBackend for crate::network::IrohRaftTransport {
    fn send(&self, frame: &crate::protocol::RuntimeFrame) {
        Self::send(self, frame);
    }
}

pub(super) fn cmd_tx_seed(addr: std::net::SocketAddr) -> u64 {
    let hash = blake3::hash(addr.to_string().as_bytes());
    let mut bytes = [0_u8; 8];
    bytes.copy_from_slice(&hash.as_bytes()[..8]);
    u64::from_le_bytes(bytes)
}

pub(super) fn deterministic_election_ticks(voters: &[String], salt: u64, deprioritized: bool) -> u64 {
    let span = super::ELECTION_MAX_TICKS.saturating_sub(super::ELECTION_MIN_TICKS).saturating_add(1).max(1);
    let voter_count = voters.iter().fold(0_u64, |acc, _| acc.saturating_add(1));
    let mix = salt.wrapping_add(voter_count);
    let base = match mix.checked_rem(span) {
        Some(rem) => super::ELECTION_MIN_TICKS.saturating_add(rem),
        None => super::ELECTION_MIN_TICKS,
    };
    if deprioritized { base.saturating_mul(2) } else { base }
}
