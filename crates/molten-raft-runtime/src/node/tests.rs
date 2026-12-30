use molten_raft_core::identity::ReplicaIdentity as _;

fn snapshot_at(index: u64, term: u64) -> molten_raft_core::model::ReplicaSnapshot {
    molten_raft_core::model::ReplicaSnapshot {
        snapshot_ref: crate::identity::labeled_ref("snapshot", &format!("{term}:{index}")),
        group_binding_ref: crate::identity::labeled_ref("group", "test"),
        membership_ref: crate::identity::labeled_ref("membership", "test"),
        config_epoch: 1,
        fencing_epoch: 1,
        last_included_index: index,
        last_included_term: term,
        application_state_ref: crate::identity::labeled_ref("app", &format!("{term}:{index}")),
        completed_requests: std::collections::BTreeMap::new(),
    }
}

#[test]
fn restore_snapshot_fence_populates_exact_noop_fence_for_genesis_snapshot() -> Result<(), String> {
    let identity = crate::identity::MoltenRaftIdentity;
    let snap = snapshot_at(1, 3);
    let mut term_fence = None;
    let mut highest = 0;

    super::recovery::replay::restore_snapshot_fence(&identity, &snap, 3, &mut term_fence, &mut highest);

    let expected_token = super::compute_fencing_token(3, 1).map_err(|err| err.to_string())?;
    let expected_ref = identity
        .entry_ref(&molten_raft_core::model::ReplicatedEntry::leader_noop(1, 3))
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
    let identity = crate::identity::MoltenRaftIdentity;
    let snap = snapshot_at(7, 1);
    let mut term_fence = None;
    let mut highest = 0;

    super::recovery::replay::restore_snapshot_fence(&identity, &snap, 1, &mut term_fence, &mut highest);

    let expected_token = super::compute_fencing_token(1, 1).map_err(|err| err.to_string())?;
    let expected_ref = identity
        .entry_ref(&molten_raft_core::model::ReplicatedEntry::leader_noop(1, 1))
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
    let identity = crate::identity::MoltenRaftIdentity;
    let existing_token = super::compute_fencing_token(2, 6).map_err(|err| err.to_string())?;
    let existing_ref = identity
        .entry_ref(&molten_raft_core::model::ReplicatedEntry::leader_noop(6, 2))
        .map_err(|err| format!("{err:?}"))?;
    let existing = super::TermFence {
        term: 2,
        term_start_index: 6,
        token: existing_token,
        commit_receipt_ref: existing_ref,
    };
    let mut term_fence = Some(existing.clone());
    let mut highest = existing_token;

    super::recovery::replay::restore_snapshot_fence(&identity, &snapshot_at(12, 2), 2, &mut term_fence, &mut highest);

    assert_eq!(term_fence, Some(existing));
    assert_eq!(highest, existing_token);
    Ok(())
}

#[test]
fn restore_snapshot_fence_older_term_raises_highest_without_setting_stale_current_fence() -> Result<(), String> {
    let identity = crate::identity::MoltenRaftIdentity;
    let mut term_fence = None;
    let mut highest = 0;

    super::recovery::replay::restore_snapshot_fence(&identity, &snapshot_at(5, 1), 2, &mut term_fence, &mut highest);

    let expected_token = super::compute_fencing_token(1, 1).map_err(|err| err.to_string())?;
    assert_eq!(highest, expected_token);
    assert!(term_fence.is_none());
    Ok(())
}

#[test]
fn restore_snapshot_fence_is_monotonic_for_non_genesis_higher_term_snapshot() -> Result<(), String> {
    let identity = crate::identity::MoltenRaftIdentity;
    let snap = snapshot_at(10, 2);
    let mut term_fence = None;
    let mut highest = super::compute_fencing_token(3, 1).map_err(|err| err.to_string())?;

    super::recovery::replay::restore_snapshot_fence(&identity, &snap, 2, &mut term_fence, &mut highest);

    let snap_token = super::compute_fencing_token(2, 10).map_err(|err| err.to_string())?;
    assert_eq!(highest, super::compute_fencing_token(3, 1).map_err(|err| err.to_string())?);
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

struct FaultStore {
    fail_hard_state: std::sync::atomic::AtomicBool,
    fail_persist_entries: std::sync::atomic::AtomicBool,
    saved_hard_states: std::sync::Mutex<Vec<crate::store::PersistedHardState>>,
    op_log: std::sync::Mutex<Vec<&'static str>>,
}

impl FaultStore {
    fn new(fail_hard_state: bool) -> Self {
        Self {
            fail_hard_state: std::sync::atomic::AtomicBool::new(fail_hard_state),
            fail_persist_entries: std::sync::atomic::AtomicBool::new(false),
            saved_hard_states: std::sync::Mutex::new(Vec::new()),
            op_log: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn failing_entries() -> Self {
        Self {
            fail_hard_state: std::sync::atomic::AtomicBool::new(false),
            fail_persist_entries: std::sync::atomic::AtomicBool::new(true),
            saved_hard_states: std::sync::Mutex::new(Vec::new()),
            op_log: std::sync::Mutex::new(Vec::new()),
        }
    }
}

impl super::RaftStorageBackend for FaultStore {
    fn save_hard_state(&self, hard_state: &crate::store::PersistedHardState) -> Result<(), super::RuntimeError> {
        if let Ok(mut guard) = self.op_log.lock() {
            guard.push("save_hard_state");
        }
        if self.fail_hard_state.load(std::sync::atomic::Ordering::Acquire) {
            return Err(super::RuntimeError::Storage("injected disk failure on save_hard_state".to_owned()));
        }
        if let Ok(mut guard) = self.saved_hard_states.lock() {
            guard.push(hard_state.clone());
        }
        Ok(())
    }

    fn persist_step_atomic(&self, batch: &crate::store::RaftStepBatch<'_>) -> Result<(), super::RuntimeError> {
        if batch.truncate_from.is_some() || !batch.entries.is_empty() {
            if let Ok(mut guard) = self.op_log.lock() {
                guard.push("persist_entries");
            }
            if self.fail_persist_entries.load(std::sync::atomic::Ordering::Acquire) {
                return Err(super::RuntimeError::Storage("injected disk failure on persist_entries".to_owned()));
            }
        }
        if batch.snapshot.is_some()
            && let Ok(mut guard) = self.op_log.lock()
        {
            guard.push("persist_snapshot");
        }
        if let Some(hard_state) = batch.hard_state {
            self.save_hard_state(hard_state)?;
        }
        Ok(())
    }

    fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, super::RuntimeError> {
        Ok(None)
    }

    fn load_genesis_seed(&self) -> Result<Option<crate::wire::GenesisSeedPayload>, super::RuntimeError> {
        Ok(None)
    }

    fn save_genesis_seed(
        &self,
        _seed: &crate::wire::GenesisSeedPayload,
        _hard_state: &crate::store::PersistedHardState,
    ) -> Result<(), super::RuntimeError> {
        Ok(())
    }

    fn save_genesis_seed_parts(
        &self,
        _snapshot_index: u64,
        _snapshot_term: u64,
        _application_state_ref: &str,
        _bytes: &[u8],
        _hard_state: &crate::store::PersistedHardState,
    ) -> Result<(), super::RuntimeError> {
        Ok(())
    }
}

struct RecordingTransport {
    sent: std::sync::Mutex<Vec<crate::wire::RuntimeFrame>>,
}

impl RecordingTransport {
    fn new() -> Self {
        Self {
            sent: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn sent_count(&self) -> usize {
        self.sent.lock().map(|g| g.len()).unwrap_or(0)
    }
}

impl super::RaftTransportBackend for RecordingTransport {
    fn send(&self, frame: &crate::wire::RuntimeFrame) {
        if let Ok(mut guard) = self.sent.lock() {
            guard.push(frame.clone());
        }
    }
}

struct FaultStateMachine {
    fail_at_index: Option<u64>,
    applied_indices: std::sync::Mutex<Vec<u64>>,
}

impl FaultStateMachine {
    fn new(fail_at_index: Option<u64>) -> Self {
        Self {
            fail_at_index,
            applied_indices: std::sync::Mutex::new(Vec::new()),
        }
    }
}

impl super::RaftStateMachine for FaultStateMachine {
    fn apply(&self, log_index: u64, _term: u64, _fencing_token: u64, payload: &[u8]) -> Result<Vec<u8>, String> {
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

    fn install_snapshot(
        &self,
        _last_included_index: u64,
        _last_included_term: u64,
        _bytes: &[u8],
    ) -> Result<(), String> {
        Ok(())
    }
}

fn test_driver(
    store: FaultStore,
    transport: RecordingTransport,
    state_machine: std::sync::Arc<dyn super::RaftStateMachine>,
) -> Result<super::driver::RuntimeDriver<FaultStore, RecordingTransport>, String> {
    let local_addr = std::net::SocketAddr::from(([127, 0, 0, 1], 19999));
    let mut peers = std::collections::BTreeMap::new();
    peers.insert("node-b".to_owned(), std::net::SocketAddr::from(([127, 0, 0, 1], 20001)));
    peers.insert("node-c".to_owned(), std::net::SocketAddr::from(([127, 0, 0, 1], 20002)));
    let config = super::RaftNodeConfig {
        group_name: "test-safety".to_owned(),
        command_schema: "test.cmd.v1".to_owned(),
        node_id: "node-a".to_owned(),
        listen_addr: local_addr,
        peers,
        key: crate::wire::ClusterKey::from_secret(&[7u8; 32]).map_err(|err| format!("cluster key: {err}"))?,
        state_dir: None,
        tick: std::time::Duration::from_millis(50),
        commit_timeout: std::time::Duration::from_secs(2),
        snapshot_threshold: 100,
        preferred_leader: None,
        bootstrap_mode: super::BootstrapMode::Immediate,
        rebuild_on_empty: false,
        relay_policy: crate::transport::MeshRelayPolicy::Disabled,
    };
    let identity = crate::identity::MoltenRaftIdentity;
    let group_binding_ref = crate::identity::labeled_ref("group", &config.group_name);
    let membership_ref = crate::identity::labeled_ref("membership", &config.group_name);
    let profile = molten_raft_core::model::ReplicaProfile {
        profile_ref: crate::identity::labeled_ref("profile", &config.group_name),
        group_binding_ref: group_binding_ref.clone(),
        service_generation: super::SERVICE_GENERATION,
        protocol_ref: crate::identity::labeled_ref("protocol", "raft-v1"),
        durable_log_ref: crate::identity::labeled_ref("log", &config.group_name),
        snapshot_store_ref: crate::identity::labeled_ref("snapshot-store", &config.group_name),
        timer_profile_ref: crate::identity::labeled_ref("timer", &config.group_name),
        entropy_profile_ref: crate::identity::labeled_ref("entropy", &config.group_name),
        placement_ref: crate::identity::labeled_ref("placement", &config.group_name),
        fencing_ref: crate::identity::labeled_ref("fencing", &config.group_name),
        fencing_epoch: super::FENCING_EPOCH,
        supervision_ref: crate::identity::labeled_ref("supervision", &config.group_name),
        resource_profile_ref: crate::identity::labeled_ref("resource", &config.group_name),
        heartbeat_ticks: super::HEARTBEAT_TICKS,
        election_min_ticks: super::ELECTION_MIN_TICKS,
        election_max_ticks: super::ELECTION_MAX_TICKS,
        max_log_entries: molten_raft_core::model::MAX_REPLICA_LOG_ENTRIES,
        snapshot_threshold_entries: config.snapshot_threshold,
        request_retention_entries: super::REQUEST_RETENTION,
        max_message_entries: molten_raft_core::model::MAX_REPLICA_MESSAGE_ENTRIES,
        max_effects_per_step: super::EFFECT_LIMIT,
    };
    let membership = molten_raft_core::model::StaticMembership {
        membership_ref,
        config_epoch: super::CONFIG_EPOCH,
        voters: vec!["node-a".to_owned(), "node-b".to_owned(), "node-c".to_owned()],
    };
    let replica = molten_raft_core::admission::initial_state("node-a".to_owned(), membership, profile, &identity)
        .map_err(|err| format!("initial replica: {err}"))?;
    let counters = std::sync::Arc::new(crate::transport::TransportCounters::default());
    let isolated = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let shutdown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let initial_telemetry = super::telemetry::build_telemetry(&super::telemetry::TelemetryInput {
        replica: &replica,
        local_addr,
        preferred_leader: None,
        tick_ms: 50,
        seeded: true,
        needs_genesis_snapshot: false,
        term_fence: None,
        highest_fencing_token: 0,
        applied_commits: 0,
        snapshots_installed: 0,
        transfers_sent: 0,
        transfers_accepted: 0,
        counters: &counters,
        isolated: &isolated,
        last_error: None,
    });
    Ok(super::driver::RuntimeDriver {
        config,
        local_addr,
        tick_ms: 50,
        command_schema_ref: crate::identity::labeled_ref("schema", "test.cmd.v1"),
        identity,
        replica,
        store,
        transport,
        counters,
        state_machine,
        payloads: std::collections::BTreeMap::new(),
        pending_snapshot_bytes: None,
        has_genesis_seed: false,
        seeded: true,
        is_bootstrap_seed: false,
        needs_genesis_snapshot: false,
        peers_known_seeded: std::collections::BTreeSet::new(),
        term_fence: None,
        highest_fencing_token: 0,
        applied_commits: 0,
        verified_last_applied: 0,
        storage_halted: None,
        apply_halted: None,
        snapshots_installed: 0,
        transfers_sent: 0,
        transfers_accepted: 0,
        last_error: None,
        ticks_since_reset: 0,
        election_timeout_ticks: 6,
        heartbeat_ticks_elapsed: 0,
        non_preferred_leader_ticks: 0,
        transfer_cooldown_ticks: 0,
        pending_proposals: std::collections::BTreeMap::new(),
        pending_reads: std::collections::BTreeMap::new(),
        dropped_replies: 0,
        telemetry: std::sync::Arc::new(super::backend::SharedTelemetry {
            snapshot: std::sync::Mutex::new(initial_telemetry),
        }),
        isolated,
        shutdown,
    })
}

#[test]
fn persist_hard_state_failure_emits_zero_send_envelopes_and_halts_replica() -> Result<(), String> {
    let store = FaultStore::new(true);
    let transport = RecordingTransport::new();
    let sm = std::sync::Arc::new(FaultStateMachine::new(None));
    let mut driver = test_driver(store, transport, sm)?;

    // RequestVote for term 1 triggers PersistHardState + Send(VoteResponse { granted: true }).
    // Because save_hard_state fails, ZERO Send envelopes may be emitted and replica state must
    // stay at term 0 / voted_for = None with storage_halted fenced!
    let vote_req = molten_raft_core::model::ReplicaMessageEnvelope {
        group_binding_ref: driver.replica.profile.group_binding_ref.clone(),
        service_generation: super::SERVICE_GENERATION,
        from: "node-b".to_owned(),
        to: "node-a".to_owned(),
        message: molten_raft_core::model::Message::RequestVote {
            term: 1,
            candidate_id: "node-b".to_owned(),
            last_log_index: 0,
            last_log_term: 0,
            config_epoch: super::CONFIG_EPOCH,
            fencing_epoch: super::FENCING_EPOCH,
        },
    };
    driver.step(molten_raft_core::model::ReplicaEvent::Message { envelope: vote_req });

    assert_eq!(
        driver.transport.sent_count(),
        0,
        "Raft §5.2 violation: must NEVER send VoteResponse when PersistHardState fails"
    );
    assert_eq!(driver.replica.current_term, 0, "replica term must not advance on failed persistence");
    assert!(driver.replica.voted_for.is_none(), "replica voted_for must not advance on failed persistence");
    assert!(driver.storage_halted.is_some(), "driver must enter storage_halted fenced state");

    // Even if storage later recovers, halted driver refuses further transitions until restart.
    driver.store.fail_hard_state.store(false, std::sync::atomic::Ordering::Release);
    driver.on_tick();
    assert_eq!(driver.transport.sent_count(), 0);
    Ok(())
}

#[test]
fn state_machine_apply_error_and_missing_payload_halt_without_advancing_last_applied() -> Result<(), String> {
    // Case A: state_machine.apply fails on index 2 after index 1 succeeds.
    let store = FaultStore::new(false);
    let transport = RecordingTransport::new();
    let sm = std::sync::Arc::new(FaultStateMachine::new(Some(2)));
    let mut driver = test_driver(store, transport, sm.clone())?;

    let payload1 = b"cmd-one".to_vec();
    let payload2 = b"cmd-two".to_vec();
    let cmd1_ref = crate::identity::content_ref_bytes(&payload1);
    let cmd2_ref = crate::identity::content_ref_bytes(&payload2);
    driver.payloads.insert(cmd1_ref.clone(), payload1);
    driver.payloads.insert(cmd2_ref.clone(), payload2);

    let entries = vec![
        molten_raft_core::model::ReplicatedEntry {
            index: 1,
            term: 1,
            request_ref: crate::identity::labeled_ref("req", "1"),
            command_ref: cmd1_ref,
            command_schema_ref: crate::identity::labeled_ref("schema", "test.cmd.v1"),
        },
        molten_raft_core::model::ReplicatedEntry {
            index: 2,
            term: 1,
            request_ref: crate::identity::labeled_ref("req", "2"),
            command_ref: cmd2_ref,
            command_schema_ref: crate::identity::labeled_ref("schema", "test.cmd.v1"),
        },
    ];

    let res = driver.apply_committed_entries(&entries);
    assert!(res.is_err(), "apply error at index 2 must fail closed");
    assert!(driver.apply_halted.is_some(), "driver must set apply_halted");
    assert_eq!(driver.applied_commits, 1, "only index 1 succeeded; index 2 must not increment applied_commits");
    assert_eq!(driver.verified_last_applied, 1, "verified_last_applied must stop at 1");
    assert_eq!(driver.replica.last_applied, 1, "replica.last_applied must NOT advance past failing entry 2");
    let last_persisted = driver
        .store
        .saved_hard_states
        .lock()
        .map_err(|_| "lock poisoned".to_owned())?
        .last()
        .cloned()
        .ok_or_else(|| "hard state persisted for entry 1".to_owned())?;
    assert_eq!(last_persisted.last_applied, 1, "persisted hard_state.last_applied must remain 1");

    // Case B: missing payload for committed entry halts immediately without advancing last_applied.
    let store_b = FaultStore::new(false);
    let transport_b = RecordingTransport::new();
    let sm_b = std::sync::Arc::new(FaultStateMachine::new(None));
    let mut driver_b = test_driver(store_b, transport_b, sm_b)?;
    let missing_entry = molten_raft_core::model::ReplicatedEntry {
        index: 1,
        term: 1,
        request_ref: crate::identity::labeled_ref("req", "missing"),
        command_ref: crate::identity::labeled_ref("cmd", "not-in-payloads"),
        command_schema_ref: crate::identity::labeled_ref("schema", "test.cmd.v1"),
    };
    let res_b = driver_b.apply_committed_entries(&[missing_entry]);
    assert!(res_b.is_err(), "missing payload must halt apply");
    assert!(driver_b.apply_halted.is_some());
    assert_eq!(driver_b.applied_commits, 0);
    assert_eq!(driver_b.replica.last_applied, 0);
    assert_eq!(driver_b.verified_last_applied, 0);
    Ok(())
}

#[test]
fn higher_term_append_entries_persists_entries_before_hard_state_and_halts_on_entry_failure() -> Result<(), String> {
    let payload = b"cmd-ordered".to_vec();
    let cmd_ref = crate::identity::content_ref_bytes(&payload);
    let entry = molten_raft_core::model::ReplicatedEntry {
        index: 1,
        term: 1,
        request_ref: crate::identity::labeled_ref("req", "ordered-1"),
        command_ref: cmd_ref.clone(),
        command_schema_ref: crate::identity::labeled_ref("schema", "test.cmd.v1"),
    };

    // Case A: Higher-term AppendEntries with entries + leader_commit must execute
    // `persist_entries` strictly BEFORE `save_hard_state` (crash-safe durability order).
    let store_ok = FaultStore::new(false);
    let transport_ok = RecordingTransport::new();
    let sm_ok = std::sync::Arc::new(FaultStateMachine::new(None));
    let mut driver_ok = test_driver(store_ok, transport_ok, sm_ok)?;
    driver_ok.payloads.insert(cmd_ref.clone(), payload.clone());
    let append_ok = molten_raft_core::model::ReplicaMessageEnvelope {
        group_binding_ref: driver_ok.replica.profile.group_binding_ref.clone(),
        service_generation: super::SERVICE_GENERATION,
        from: "node-b".to_owned(),
        to: "node-a".to_owned(),
        message: molten_raft_core::model::Message::AppendEntries {
            term: 1,
            leader_id: "node-b".to_owned(),
            prev_log_index: 0,
            prev_log_term: 0,
            entries: vec![entry.clone()],
            leader_commit: 1,
            config_epoch: super::CONFIG_EPOCH,
            fencing_epoch: super::FENCING_EPOCH,
        },
    };
    driver_ok.step(molten_raft_core::model::ReplicaEvent::Message { envelope: append_ok });
    assert!(driver_ok.storage_halted.is_none(), "healthy persist must not halt");
    let ops = driver_ok.store.op_log.lock().map_err(|_| "op_log lock poisoned".to_owned())?.clone();
    let entries_pos = ops
        .iter()
        .position(|op| *op == "persist_entries")
        .ok_or_else(|| "expected persist_entries to be called".to_owned())?;
    let hard_pos = ops
        .iter()
        .position(|op| *op == "save_hard_state")
        .ok_or_else(|| "expected save_hard_state to be called".to_owned())?;
    assert!(
        entries_pos < hard_pos,
        "persist_entries must execute BEFORE save_hard_state (observed op order: {ops:?})"
    );

    // Case B: Failure in `persist_entries` must abort BEFORE `save_hard_state`, emit ZERO
    // Send envelopes, leave replica uncommitted, and latch `storage_halted`.
    let store_fail = FaultStore::failing_entries();
    let transport_fail = RecordingTransport::new();
    let sm_fail = std::sync::Arc::new(FaultStateMachine::new(None));
    let mut driver_fail = test_driver(store_fail, transport_fail, sm_fail)?;
    driver_fail.payloads.insert(cmd_ref, payload);
    let append_fail = molten_raft_core::model::ReplicaMessageEnvelope {
        group_binding_ref: driver_fail.replica.profile.group_binding_ref.clone(),
        service_generation: super::SERVICE_GENERATION,
        from: "node-b".to_owned(),
        to: "node-a".to_owned(),
        message: molten_raft_core::model::Message::AppendEntries {
            term: 1,
            leader_id: "node-b".to_owned(),
            prev_log_index: 0,
            prev_log_term: 0,
            entries: vec![entry],
            leader_commit: 1,
            config_epoch: super::CONFIG_EPOCH,
            fencing_epoch: super::FENCING_EPOCH,
        },
    };
    driver_fail.step(molten_raft_core::model::ReplicaEvent::Message { envelope: append_fail });
    let saved = driver_fail.store.saved_hard_states.lock().map_err(|_| "saved_hard_states lock".to_owned())?;
    assert!(
        saved.is_empty(),
        "save_hard_state must NOT run when persist_entries fails (preventing commit_index > last_log_index)"
    );
    assert_eq!(driver_fail.transport.sent_count(), 0, "must emit zero Send frames on persist_entries failure");
    assert_eq!(driver_fail.replica.current_term, 0, "term must not advance on persist_entries failure");
    assert_eq!(driver_fail.replica.commit_index, 0, "commit_index must not advance on persist_entries failure");
    assert!(driver_fail.storage_halted.is_some(), "driver must latch storage_halted");
    Ok(())
}
