//! Internal driver command, telemetry container, election timeout seeding, and storage/transport
//! backend seam traits.

use std::net::SocketAddr;
use std::sync::Mutex;

use molten_raft_core::model::ReadMode;
use tokio::sync::oneshot;

use super::CommitOutcome;
use super::ELECTION_MAX_TICKS;
use super::ELECTION_MIN_TICKS;
use super::RaftTelemetry;
use super::ReadBarrierOutcome;
use super::RuntimeError;
use crate::store::PersistedHardState;
use crate::store::RaftStepBatch;
use crate::store::RedbRaftStore;
use crate::transport::IrohRaftTransport;
use crate::wire::GenesisSeedPayload;
use crate::wire::RuntimeFrame;

pub(super) enum DriverCommand {
    Propose {
        expected_fence: Option<(u64, u64)>,
        request_ref: String,
        payload: Vec<u8>,
        reply: oneshot::Sender<Result<CommitOutcome, RuntimeError>>,
    },
    ReadIndex {
        request_ref: String,
        mode: ReadMode,
        reply: oneshot::Sender<Result<ReadBarrierOutcome, RuntimeError>>,
    },
    TransferLeadership {
        target_id: String,
        reply: oneshot::Sender<Result<(), RuntimeError>>,
    },
    Shutdown {
        ack: oneshot::Sender<()>,
    },
}

pub(super) struct SharedTelemetry {
    pub(super) snapshot: Mutex<RaftTelemetry>,
}

pub(super) struct PendingProposal {
    pub(super) term: u64,
    pub(super) log_index: u64,
    pub(super) reply: oneshot::Sender<Result<CommitOutcome, RuntimeError>>,
}

pub(super) struct PendingRead {
    pub(super) term: u64,
    pub(super) reply: oneshot::Sender<Result<ReadBarrierOutcome, RuntimeError>>,
}

pub(super) trait RaftStorageBackend {
    fn save_hard_state(&self, hard_state: &PersistedHardState) -> Result<(), RuntimeError>;
    fn persist_step_atomic(&self, batch: &RaftStepBatch<'_>) -> Result<(), RuntimeError>;
    fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, RuntimeError>;
    fn load_genesis_seed(&self) -> Result<Option<GenesisSeedPayload>, RuntimeError>;
    fn save_genesis_seed(&self, seed: &GenesisSeedPayload, hard_state: &PersistedHardState)
    -> Result<(), RuntimeError>;
    fn save_genesis_seed_parts(
        &self,
        snapshot_index: u64,
        snapshot_term: u64,
        application_state_ref: &str,
        bytes: &[u8],
        hard_state: &PersistedHardState,
    ) -> Result<(), RuntimeError>;
}

impl RaftStorageBackend for RedbRaftStore {
    fn save_hard_state(&self, hard_state: &PersistedHardState) -> Result<(), RuntimeError> {
        Self::save_hard_state(self, hard_state)
    }

    fn persist_step_atomic(&self, batch: &RaftStepBatch<'_>) -> Result<(), RuntimeError> {
        let _commits = Self::persist_step_atomic(self, batch)?;
        Ok(())
    }

    fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, RuntimeError> {
        Self::load_snapshot_bytes(self)
    }

    fn load_genesis_seed(&self) -> Result<Option<GenesisSeedPayload>, RuntimeError> {
        Self::load_genesis_seed(self)
    }

    fn save_genesis_seed(
        &self,
        seed: &GenesisSeedPayload,
        hard_state: &PersistedHardState,
    ) -> Result<(), RuntimeError> {
        Self::save_genesis_seed(self, seed, hard_state)
    }

    fn save_genesis_seed_parts(
        &self,
        snapshot_index: u64,
        snapshot_term: u64,
        application_state_ref: &str,
        bytes: &[u8],
        hard_state: &PersistedHardState,
    ) -> Result<(), RuntimeError> {
        Self::save_genesis_seed_parts(self, snapshot_index, snapshot_term, application_state_ref, bytes, hard_state)
    }
}

pub(super) trait RaftTransportBackend {
    fn send(&self, frame: &RuntimeFrame);
}

impl RaftTransportBackend for IrohRaftTransport {
    fn send(&self, frame: &RuntimeFrame) {
        Self::send(self, frame);
    }
}

pub(super) fn cmd_tx_seed(addr: SocketAddr) -> u64 {
    let hash = blake3::hash(addr.to_string().as_bytes());
    let mut bytes = [0_u8; 8];
    bytes.copy_from_slice(&hash.as_bytes()[..8]);
    u64::from_le_bytes(bytes)
}

pub(super) fn deterministic_election_ticks(voters: &[String], salt: u64, deprioritized: bool) -> u64 {
    let span = ELECTION_MAX_TICKS.saturating_sub(ELECTION_MIN_TICKS).saturating_add(1).max(1);
    let voter_count = voters.iter().fold(0_u64, |acc, _| acc.saturating_add(1));
    let mix = salt.wrapping_add(voter_count);
    let base = match mix.checked_rem(span) {
        Some(rem) => ELECTION_MIN_TICKS.saturating_add(rem),
        None => ELECTION_MIN_TICKS,
    };
    if deprioritized { base.saturating_mul(2) } else { base }
}
