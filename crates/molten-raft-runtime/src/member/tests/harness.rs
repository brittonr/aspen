//! Test driver builder for [`crate::member::looping::NodeDriver`] fault-injection tests.

fn sample_test_config_and_replica(
    local_addr: std::net::SocketAddr,
    identity: &crate::naming::ClusterNodeIdentity,
) -> Result<(crate::member::ConsensusNodeConfig, molten_raft_core::model::ReplicaState), String> {
    let mut peers = std::collections::BTreeMap::new();
    peers.insert("node-b".to_owned(), std::net::SocketAddr::from(([127, 0, 0, 1], 20001)));
    peers.insert("node-c".to_owned(), std::net::SocketAddr::from(([127, 0, 0, 1], 20002)));
    let config = crate::member::ConsensusNodeConfig {
        group_name: "test-safety".to_owned(),
        command_schema: "test.cmd.v1".to_owned(),
        node_id: "node-a".to_owned(),
        listen_addr: local_addr,
        peers,
        key: crate::protocol::ClusterKey::from_secret(&[7u8; 32]).map_err(|err| format!("cluster key: {err}"))?,
        state_dir: None,
        tick: std::time::Duration::from_millis(50),
        commit_timeout: std::time::Duration::from_secs(2),
        snapshot_threshold: 100,
        preferred_leader: None,
        bootstrap_mode: crate::member::BootstrapMode::Immediate,
        rebuild_on_empty: false,
        relay_policy: crate::network::MeshRelayPolicy::Disabled,
    };
    let group_binding_ref = crate::naming::labeled_ref(crate::naming::RefDomain("group"), &config.group_name);
    let membership_ref = crate::naming::labeled_ref(crate::naming::RefDomain("membership"), &config.group_name);
    let profile = molten_raft_core::model::ReplicaProfile {
        profile_ref: crate::naming::labeled_ref(crate::naming::RefDomain("profile"), &config.group_name),
        group_binding_ref,
        service_generation: crate::member::SERVICE_GENERATION,
        protocol_ref: crate::naming::labeled_ref(crate::naming::RefDomain("protocol"), "raft-v1"),
        durable_log_ref: crate::naming::labeled_ref(crate::naming::RefDomain("log"), &config.group_name),
        snapshot_store_ref: crate::naming::labeled_ref(crate::naming::RefDomain("snapshot-store"), &config.group_name),
        timer_profile_ref: crate::naming::labeled_ref(crate::naming::RefDomain("timer"), &config.group_name),
        entropy_profile_ref: crate::naming::labeled_ref(crate::naming::RefDomain("entropy"), &config.group_name),
        placement_ref: crate::naming::labeled_ref(crate::naming::RefDomain("placement"), &config.group_name),
        fencing_ref: crate::naming::labeled_ref(crate::naming::RefDomain("fencing"), &config.group_name),
        fencing_epoch: crate::member::FENCING_EPOCH,
        supervision_ref: crate::naming::labeled_ref(crate::naming::RefDomain("supervision"), &config.group_name),
        resource_profile_ref: crate::naming::labeled_ref(crate::naming::RefDomain("resource"), &config.group_name),
        heartbeat_ticks: crate::member::HEARTBEAT_TICKS,
        election_min_ticks: crate::member::ELECTION_MIN_TICKS,
        election_max_ticks: crate::member::ELECTION_MAX_TICKS,
        max_log_entries: molten_raft_core::model::MAX_REPLICA_LOG_ENTRIES,
        snapshot_threshold_entries: config.snapshot_threshold,
        request_retention_entries: crate::member::REQUEST_RETENTION,
        max_message_entries: molten_raft_core::model::MAX_REPLICA_MESSAGE_ENTRIES,
        max_effects_per_step: crate::member::EFFECT_LIMIT,
    };
    let membership = molten_raft_core::model::StaticMembership {
        membership_ref,
        config_epoch: crate::member::CONFIG_EPOCH,
        voters: vec!["node-a".to_owned(), "node-b".to_owned(), "node-c".to_owned()],
    };
    let replica = molten_raft_core::admission::initial_state("node-a".to_owned(), membership, profile, identity)
        .map_err(|err| format!("initial replica: {err}"))?;
    debug_assert_eq!(replica.node_id, config.node_id);
    debug_assert_eq!(replica.membership.voters.len(), 3);
    Ok((config, replica))
}

pub(super) fn test_driver(
    store: super::FaultStore,
    transport: super::RecordingTransport,
    state_machine: std::sync::Arc<dyn crate::member::RaftStateMachine>,
) -> Result<crate::member::looping::NodeDriver<super::FaultStore, super::RecordingTransport>, String> {
    let local_addr = std::net::SocketAddr::from(([127, 0, 0, 1], 19999));
    let identity = crate::naming::ClusterNodeIdentity;
    let (config, replica) = sample_test_config_and_replica(local_addr, &identity)?;
    debug_assert_eq!(replica.node_id, config.node_id);
    let counters = std::sync::Arc::new(crate::network::TransportCounters::default());
    let isolated = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let shutdown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let initial_telemetry = crate::member::metrics::build_telemetry(&crate::member::metrics::TelemetryInput {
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
    debug_assert_eq!(initial_telemetry.term, replica.current_term);
    Ok(crate::member::looping::NodeDriver {
        config,
        local_addr,
        tick_ms: 50,
        command_schema_ref: crate::naming::labeled_ref(crate::naming::RefDomain("schema"), "test.cmd.v1"),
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
        election_deadline_ticks: 6,
        heartbeat_ticks_elapsed: 0,
        non_preferred_leader_ticks: 0,
        transfer_cooldown_ticks: 0,
        pending_proposals: std::collections::BTreeMap::new(),
        pending_reads: std::collections::BTreeMap::new(),
        dropped_replies: 0,
        telemetry: std::sync::Arc::new(crate::member::backend::SharedTelemetry {
            snapshot: std::sync::Mutex::new(initial_telemetry),
        }),
        isolated,
        shutdown,
    })
}
