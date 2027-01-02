//! Internal driver command, telemetry container, election timeout seeding, and storage/transport
//! backend seam traits.

pub(super) enum DriverCommand {
    Propose {
        expected_fence: Option<(u64, u64)>,
        request_ref: String,
        payload: Vec<u8>,
        reply: tokio::sync::oneshot::Sender<Result<super::CommitOutcome, super::NodeError>>,
    },
    ReadIndex {
        request_ref: String,
        mode: molten_raft_core::model::ReadMode,
        reply: tokio::sync::oneshot::Sender<Result<super::ReadBarrierOutcome, super::NodeError>>,
    },
    TransferLeadership {
        target_id: String,
        reply: tokio::sync::oneshot::Sender<Result<(), super::NodeError>>,
    },
    Shutdown {
        ack: tokio::sync::oneshot::Sender<()>,
    },
}

pub(super) struct SharedTelemetry {
    pub(super) snapshot: std::sync::Mutex<super::NodeTelemetry>,
}

pub(super) struct PendingProposal {
    pub(super) term: u64,
    pub(super) log_index: u64,
    pub(super) reply: tokio::sync::oneshot::Sender<Result<super::CommitOutcome, super::NodeError>>,
}

pub(super) struct PendingRead {
    pub(super) term: u64,
    pub(super) reply: tokio::sync::oneshot::Sender<Result<super::ReadBarrierOutcome, super::NodeError>>,
}

pub(super) trait RaftStorageBackend {
    fn save_hard_state(&self, hard_state: &crate::storage::PersistedHardState) -> Result<(), super::NodeError>;
    fn persist_step_atomic(&self, batch: &crate::storage::LogStepBatch<'_>) -> Result<(), super::NodeError>;
    fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, super::NodeError>;
    fn load_genesis_seed(&self) -> Result<Option<crate::protocol::GenesisSeedPayload>, super::NodeError>;
    fn save_genesis_seed(
        &self,
        seed: &crate::protocol::GenesisSeedPayload,
        hard_state: &crate::storage::PersistedHardState,
    ) -> Result<(), super::NodeError>;
    fn save_genesis_seed_parts(
        &self,
        seed: crate::storage::GenesisSeedParts<'_>,
        hard_state: &crate::storage::PersistedHardState,
    ) -> Result<(), super::NodeError>;
}

impl RaftStorageBackend for crate::storage::RedbLogStore {
    fn save_hard_state(&self, hard_state: &crate::storage::PersistedHardState) -> Result<(), super::NodeError> {
        Self::save_hard_state(self, hard_state)
    }

    fn persist_step_atomic(&self, batch: &crate::storage::LogStepBatch<'_>) -> Result<(), super::NodeError> {
        let _commits = Self::persist_step_atomic(self, batch)?;
        Ok(())
    }

    fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, super::NodeError> {
        Self::load_snapshot_bytes(self)
    }

    fn load_genesis_seed(&self) -> Result<Option<crate::protocol::GenesisSeedPayload>, super::NodeError> {
        Self::load_genesis_seed(self)
    }

    fn save_genesis_seed(
        &self,
        seed: &crate::protocol::GenesisSeedPayload,
        hard_state: &crate::storage::PersistedHardState,
    ) -> Result<(), super::NodeError> {
        Self::save_genesis_seed(self, seed, hard_state)
    }

    fn save_genesis_seed_parts(
        &self,
        seed: crate::storage::GenesisSeedParts<'_>,
        hard_state: &crate::storage::PersistedHardState,
    ) -> Result<(), super::NodeError> {
        Self::save_genesis_seed_parts(self, seed, hard_state)
    }
}

pub(super) trait RaftTransportBackend {
    fn send(&self, frame: &crate::protocol::WireFrame);
}

impl RaftTransportBackend for crate::network::IrohPeerTransport {
    fn send(&self, frame: &crate::protocol::WireFrame) {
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

pub(super) struct DriverBuildInput {
    pub(super) config: super::ConsensusNodeConfig,
    pub(super) recovered: super::recovery::boot::RecoveredStartupState,
    pub(super) transport: crate::network::IrohPeerTransport,
    pub(super) state_machine: std::sync::Arc<dyn super::RaftStateMachine>,
    pub(super) isolated: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

fn build_initial_telemetry(
    config: &super::ConsensusNodeConfig,
    recovered: &super::recovery::boot::RecoveredStartupState,
    transport: &crate::network::IrohPeerTransport,
    tick_ms: u64,
    isolated: &std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> std::sync::Arc<SharedTelemetry> {
    let initial = super::metrics::build_telemetry(&super::metrics::TelemetryInput {
        replica: &recovered.replica,
        local_addr: transport.local_addr(),
        preferred_leader: config.preferred_leader.as_deref(),
        tick_ms,
        seeded: recovered.seeded,
        needs_genesis_snapshot: recovered.needs_genesis_snapshot,
        term_fence: recovered.term_fence.as_ref(),
        highest_fencing_token: recovered.highest_fencing_token,
        applied_commits: recovered.applied_commits,
        snapshots_installed: 0,
        transfers_sent: 0,
        transfers_accepted: 0,
        counters: transport.counters(),
        isolated,
        last_error: None,
    });
    debug_assert_eq!(initial.term, recovered.replica.current_term);
    debug_assert_eq!(initial.applied_commits, recovered.applied_commits);
    std::sync::Arc::new(SharedTelemetry {
        snapshot: std::sync::Mutex::new(initial),
    })
}

pub(super) fn build_driver(
    input: DriverBuildInput,
) -> Result<(super::looping::NodeDriver, std::sync::Arc<SharedTelemetry>, std::net::SocketAddr), super::NodeError> {
    let DriverBuildInput {
        config,
        recovered,
        transport,
        state_machine,
        isolated,
        shutdown,
    } = input;
    let local_addr = transport.local_addr();
    let counters = std::sync::Arc::clone(transport.counters());
    let is_deprioritized = config.preferred_leader.as_deref().is_some_and(|pref| pref != config.node_id);
    let initial_election_ticks =
        deterministic_election_ticks(&recovered.voter_list, cmd_tx_seed(local_addr), is_deprioritized);
    let tick_ms = u64::try_from(config.tick.as_millis())
        .map_err(|_| super::NodeError::Config("raft tick duration exceeds u64 milliseconds".to_owned()))?;
    let telemetry = build_initial_telemetry(&config, &recovered, &transport, tick_ms, &isolated);
    let verified_last_applied = recovered.replica.last_applied;
    let driver = super::looping::NodeDriver {
        config,
        local_addr,
        tick_ms,
        command_schema_ref: recovered.command_schema_ref,
        identity: recovered.identity,
        replica: recovered.replica,
        store: recovered.store,
        transport,
        counters,
        state_machine,
        payloads: recovered.payloads,
        pending_snapshot_bytes: None,
        has_genesis_seed: recovered.has_genesis_seed,
        seeded: recovered.seeded,
        is_bootstrap_seed: recovered.is_bootstrap_seed,
        needs_genesis_snapshot: recovered.needs_genesis_snapshot,
        peers_known_seeded: std::collections::BTreeSet::new(),
        term_fence: recovered.term_fence,
        highest_fencing_token: recovered.highest_fencing_token,
        applied_commits: recovered.applied_commits,
        verified_last_applied,
        storage_halted: None,
        apply_halted: None,
        snapshots_installed: 0,
        transfers_sent: 0,
        transfers_accepted: 0,
        last_error: None,
        ticks_since_reset: 0,
        election_deadline_ticks: initial_election_ticks,
        heartbeat_ticks_elapsed: 0,
        non_preferred_leader_ticks: 0,
        transfer_cooldown_ticks: 0,
        pending_proposals: std::collections::BTreeMap::new(),
        pending_reads: std::collections::BTreeMap::new(),
        dropped_replies: 0,
        telemetry: std::sync::Arc::clone(&telemetry),
        isolated,
        shutdown,
    };
    debug_assert_eq!(driver.local_addr, local_addr);
    debug_assert!(driver.election_deadline_ticks >= super::ELECTION_MIN_TICKS);
    Ok((driver, telemetry, local_addr))
}
