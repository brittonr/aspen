//! Root integration tests for `crate::quorum`: ledger, catalog, and MCP classification of control
//! registry and consensus artifacts. Pure facade, text-screen, golden, and Redb persistence tests
//! live in `molten-runtime-policy-shell`.

#![cfg(test)]

use crate::quorum::*;

type ListInput = crate::inventory::ListInput;
type VisibilityInput = crate::inventory::VisibilityInput;
type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;

fn io(value: &PackedValue) -> IoValue {
    crate::codec::iovalue_from_packed(value).expect("iovalue")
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

#[test]
fn ledger_catalog_and_mcp_classify_raft_artifacts() {
    let runtime = run_control_registry_fixture().expect("runtime");
    assert_eq!(crate::journal::artifact_kind(&io(&runtime.manifest.value)), "raft-group-manifest");
    assert_eq!(crate::journal::artifact_kind(&io(&runtime.log_entries[0].value)), "raft-log-entry");
    let registry_receipt = io(&runtime.registry_receipts[0].value);
    assert_eq!(crate::journal::artifact_kind(&registry_receipt), "control-registry-receipt");
    let ledger_root = temp_dir("ledger");
    crate::journal::import_artifact(&ledger_root, &registry_receipt).expect("import registry receipt");
    let registry = temp_dir("catalog");
    let listed = crate::inventory::list(&registry, Some(&ledger_root), &ListInput {
        kind: Some("control-registry-receipt".to_owned()),
        visibility: VisibilityInput::default(),
    })
    .expect("catalog list");
    assert_eq!(listed.items.len(), 1);
    let kind = crate::codec::record("kind", vec![crate::codec::string("control-registry-receipt")]);
    let request = crate::inventory_api::mcp_request_value("catalog.list", vec![kind]).expect("mcp request");
    let mcp = crate::inventory_api::call(&registry, Some(&ledger_root), &request).expect("mcp call");
    assert_eq!(mcp.decision, "pass");
    let rendered = crate::codec::to_text(&mcp.response_value).expect("render mcp");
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
        assert_eq!(crate::journal::artifact_kind(&io(value)), kind);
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
