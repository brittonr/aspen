//! Shell tests of the control registry: the text command screen, Redb persistence, and ledger,
//! catalog and MCP classification of registry artifacts. Pure registry behavior is tested in
//! `molten_coordination_core::registry`.

use super::*;

type ListInput = crate::catalog::ListInput;
type VisibilityInput = crate::catalog::VisibilityInput;
type IoValue = preserves::IOValue;

fn packed_text(source: &str) -> PackedValue {
    let value = crate::preserves_rail::parse_text(source).expect("parse text");
    crate::preserves_rail::packed_from_iovalue(&value).expect("packed value")
}

fn io(value: &PackedValue) -> IoValue {
    crate::preserves_rail::iovalue_from_packed(value).expect("iovalue")
}

fn test_ref(label: &str) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record("raft-control-test-ref", vec![
        molten_preserves_core::build::string(label),
    ]))
}

fn temp_dir(label: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_molten_temp_dirs();
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("molten-raft-control-{label}-{}-{id}", std::process::id()));
    if path.exists() {
        std::fs::remove_dir_all(&path).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&path).expect("create temp dir");
    path
}

fn envelope(runtime: &ControlRegistryRuntime, session: &str, sequence: u64, command: PackedValue) -> PackedValue {
    raft_command_envelope_value(&RaftCommandEnvelopeInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        client_session: session.to_owned(),
        sequence,
        command,
        authority_refs: vec![test_ref("authority")],
        policy_refs: runtime.manifest.policy_refs.clone(),
        resource_refs: runtime.manifest.resource_refs.clone(),
        evidence_refs: vec![test_ref("evidence")],
    })
    .expect("envelope")
}

#[test]
fn text_command_screen_flags_rendered_non_control_plane_payloads() {
    // The markers match anywhere in the rendering, so `comm` also flags `<unknown-command ...>`.
    let flagged = [
        "<actor-message-v1 \"hello\">",
        "<envelope {kind: \"gossip\"}>",
        "[docs 1]",
        "<unknown-command \"x\">",
    ];
    for source in flagged {
        assert!(TextCommandScreen.carries_non_control_plane_payload(&packed_text(source)), "{source}");
    }
    for source in ["<mystery-raft-payload-v1 \"malformed\">", "<set-policy \"x\">", "42"] {
        assert!(!TextCommandScreen.carries_non_control_plane_payload(&packed_text(source)), "{source}");
    }
}

#[test]
fn actor_messages_and_missing_authority_do_not_append() {
    let manifest = control_registry_fixture_manifest_value().expect("manifest");
    let mut runtime = new_control_registry_runtime(&manifest).expect("runtime");
    let actor_message = envelope(&runtime, "client:bad", 1, packed_text("<actor-message-v1 \"hello\">"));
    let denied = propose_control_registry_command(&mut runtime, &actor_message).expect("deny actor message");
    assert_eq!(denied.decision, "deny");
    assert!(denied.log_entry.is_none());
    assert!(runtime.log_entries.is_empty());
    assert!(denied.registry_receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("non-control")));
    let transition = propose_control_registry_transition_core(&runtime, &actor_message).expect("pure deny");
    assert!(transition.state_after.is_none());

    let unknown = envelope(&runtime, "client:bad", 2, packed_text("<mystery-raft-payload-v1 \"malformed\">"));
    let denied = propose_control_registry_command(&mut runtime, &unknown).expect("deny unknown command");
    assert_eq!(denied.registry_receipt.diagnostics, vec!["unknown Raft command schema".to_owned()]);
    assert!(runtime.log_entries.is_empty());
}

#[test]
fn shell_wrappers_keep_the_invalid_harness_failure_and_message() {
    let error = parse_raft_group_manifest(&packed_text("<raft-group-manifest-v1>")).expect_err("short manifest");
    assert!(matches!(error, Failure::InvalidHarness(_)));
    assert_eq!(
        error.to_string(),
        "invalid harness artifact: expected <raft-group-manifest-v1 ...> with explicit profile"
    );
    let config = ClusterConsensusConfig {
        algorithm_profile: "raftt".to_owned(),
        ..ClusterConsensusConfig::default()
    };
    let error = validate_cluster_consensus_config(&config).expect_err("unknown profile");
    assert_eq!(error.to_string(), "invalid harness artifact: unsupported consensus algorithm profile raftt");
    let expected = kernel::ClusterConsensusConfig {
        algorithm_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        profile_version: Some(CONSENSUS_PROFILE_VERSION_RAFT.to_owned()),
        placement_ref: None,
        required_evidence_refs: Vec::new(),
    };
    assert_eq!(ClusterConsensusConfig::default().to_kernel(), expected);
}

#[test]
fn redb_store_persists_logs_snapshots_sessions_and_receipts() {
    let runtime = run_control_registry_fixture().expect("runtime");
    let snapshot = snapshot_control_registry(&RaftSnapshotInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        term: runtime.term,
        index: runtime.committed_index,
        state: runtime.state.value.clone(),
        log_refs: runtime.log_entries.iter().map(|entry| entry.entry_ref.clone()).collect(),
    })
    .expect("snapshot");
    let root = temp_dir("redb-store");
    let empty = control_registry_store_status(&root).expect("empty store status");
    assert_eq!(empty, ControlRegistryStoreStatus {
        log_count: 0,
        snapshot_count: 0,
        session_count: 0,
        receipt_count: 0,
    });
    persist_control_registry_runtime(&root, &runtime, &snapshot).expect("persist runtime");
    let status = control_registry_store_status(&root).expect("store status");
    let expected_log_count = u64::try_from(runtime.log_entries.len()).expect("log count");
    let expected_session_count = u64::try_from(runtime.state.client_sessions.len()).expect("session count");
    let expected_receipt_count =
        runtime.registry_receipts.len() + runtime.commit_receipts.len() + runtime.predicate_receipts.len();
    assert_eq!(status.log_count, expected_log_count);
    assert_eq!(status.snapshot_count, 1);
    assert_eq!(status.session_count, expected_session_count);
    assert_eq!(status.receipt_count, u64::try_from(expected_receipt_count).expect("receipt count"));
}

#[test]
fn ledger_catalog_and_mcp_classify_raft_artifacts() {
    let runtime = run_control_registry_fixture().expect("runtime");
    assert_eq!(crate::ledger::artifact_kind(&io(&runtime.manifest.value)), "raft-group-manifest");
    assert_eq!(crate::ledger::artifact_kind(&io(&runtime.log_entries[0].value)), "raft-log-entry");
    let registry_receipt = io(&runtime.registry_receipts[0].value);
    assert_eq!(crate::ledger::artifact_kind(&registry_receipt), "control-registry-receipt");
    let ledger_root = temp_dir("ledger");
    crate::ledger::import_artifact(&ledger_root, &registry_receipt).expect("import registry receipt");
    let registry = temp_dir("catalog");
    let listed = crate::catalog::list(&registry, Some(&ledger_root), &ListInput {
        kind: Some("control-registry-receipt".to_owned()),
        visibility: VisibilityInput::default(),
    })
    .expect("catalog list");
    assert_eq!(listed.items.len(), 1);
    let kind = crate::preserves_rail::record("kind", vec![crate::preserves_rail::string("control-registry-receipt")]);
    let request = crate::catalog_mcp::mcp_request_value("catalog.list", vec![kind]).expect("mcp request");
    let mcp = crate::catalog_mcp::call(&registry, Some(&ledger_root), &request).expect("mcp call");
    assert_eq!(mcp.decision, "pass");
    let rendered = crate::preserves_rail::to_text(&mcp.response_value).expect("render mcp");
    assert!(rendered.contains("control-registry-receipt"));
}

#[test]
fn ledger_classifies_consensus_receipts() {
    let runtime = run_control_registry_fixture().expect("runtime");
    let registry = default_consensus_engine_registry().expect("engine registry");
    let admission = resolve_control_registry_model_engine(&runtime.manifest).expect("admission");
    let normalized = normalized_raft_commit_receipt_value(&runtime.commit_receipts[0], INITIAL_CONSENSUS_ENGINE_EPOCH)
        .expect("normalized");
    let claim = consensus_claim_boundary_receipt(&ConsensusClaimBoundaryInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        claim: "byzantine-tolerance".to_owned(),
        evidence_refs: vec![test_ref("evidence")],
    })
    .expect("claim");
    let (placement, simulation) = placement_and_simulation();
    let conformance = consensus_engine_conformance_receipt(&ConsensusEngineConformanceInput {
        algorithm_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        profile_version: CONSENSUS_PROFILE_VERSION_RAFT.to_owned(),
        fixture_id: "raft-control-registry-fixture".to_owned(),
        passed_cases: required_conformance_cases().iter().map(|value| (*value).to_owned()).collect(),
        expected_state_ref: runtime.state.state_ref.clone(),
        actual_state_ref: runtime.state.state_ref.clone(),
        normalized_receipt_refs: vec![molten_preserves_core::build::canonical_hash(&normalized)],
    })
    .expect("conformance");
    let switchover = consensus_engine_model_switchover_receipt(&ConsensusEngineSwitchoverInput {
        source_profile: CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL.to_owned(),
        source_version: CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL.to_owned(),
        target_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        target_version: CONSENSUS_PROFILE_VERSION_RAFT.to_owned(),
        active_engine_epoch: INITIAL_CONSENSUS_ENGINE_EPOCH,
        target_engine_epoch: INITIAL_CONSENSUS_ENGINE_EPOCH + NEXT_CONSENSUS_ENGINE_EPOCH_STEP,
        source_state_ref: runtime.state.state_ref.clone(),
        target_bootstrap_state_ref: runtime.state.state_ref.clone(),
        membership_refs: vec![test_ref("membership")],
        placement_refs: vec![placement.report_ref.clone()],
        replay_conformance_refs: vec![conformance.receipt_ref.clone()],
        currentness_evidence_refs: vec![test_ref("currentness")],
        operator_approval_refs: vec![test_ref("operator-approval")],
        rollback_posture: "rollback-supported".to_owned(),
    })
    .expect("switchover");
    let kinds = [
        (&registry.value, "consensus-engine-registry"),
        (&admission.value, "consensus-engine-admission-receipt"),
        (&normalized, "consensus-engine-receipt"),
        (&claim.value, "consensus-non-claim-receipt"),
        (&placement.value, "consensus-placement-report"),
        (&simulation.value, "consensus-simulation-receipt"),
        (&conformance.value, "consensus-engine-conformance-receipt"),
        (&switchover.value, "consensus-engine-switchover-receipt"),
    ];
    for (value, kind) in kinds {
        assert_eq!(crate::ledger::artifact_kind(&io(value)), kind);
    }
}

fn placement_and_simulation() -> (ConsensusPlacementReport, ConsensusSimulationReceipt) {
    let members = vec![test_ref("member-a"), test_ref("member-b"), test_ref("member-c")];
    let placement = consensus_placement_report(&ConsensusPlacementInput {
        group_id: DEFAULT_GROUP_ID.to_owned(),
        candidate_members: members.clone(),
        admitted_members: members.clone(),
        fault_domain_refs: vec![test_ref("domain-a"), test_ref("domain-b"), test_ref("domain-c")],
        fault_domain_policy_ref: test_ref("fault-policy"),
        membership_refs: vec![test_ref("membership")],
        placement_policy_refs: vec![test_ref("placement-policy")],
        majority_reachable: true,
        latency_diagnostics: Vec::new(),
        denied_candidates: Vec::new(),
        refresh_refs: Vec::new(),
    })
    .expect("placement");
    let simulation = run_consensus_simulation(&ConsensusSimulationInput {
        scenario: SCENARIO_MAJORITY_PROGRESS.to_owned(),
        algorithm_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        topology_ref: test_ref("topology"),
        connected_replicas: members.len(),
        membership_refs: members,
        fault_plan_ref: test_ref("fault-plan"),
        operation_ids: vec![test_ref("operation")],
        proposer_ref: None,
        required_evidence_refs: Vec::new(),
        placement_ref: Some(placement.report_ref.clone()),
        local_state_fresh: true,
        requested_read_consistency: READ_CONSISTENCY_LINEARIZABLE.to_owned(),
    })
    .expect("simulation");
    (placement, simulation)
}
