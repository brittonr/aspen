//! Placement reports and fault-scenario simulations, positive and negative.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
const MINORITY_CONNECTED_REPLICAS: usize = 1;
const EXPERIMENTAL_CONNECTED_REPLICAS: usize = 3;

fn refs(prefix: &str, count: usize) -> Vec<String> {
    (0..count).map(|index| super::support::test_ref(&format!("{prefix}-{index}"))).collect()
}

fn placement_input(members: Vec<String>, fault_domains: Vec<String>) -> crate::roster::ConsensusPlacementInput {
    crate::roster::ConsensusPlacementInput {
        group_id: crate::roster::DEFAULT_GROUP_ID.to_owned(),
        candidate_members: members.clone(),
        admitted_members: members,
        fault_domain_refs: fault_domains,
        fault_domain_policy_ref: super::support::test_ref("fault-policy"),
        membership_refs: vec![super::support::test_ref("membership")],
        placement_policy_refs: vec![super::support::test_ref("placement-policy")],
        majority_reachable: true,
        latency_diagnostics: vec!["bounded-fixture-latency".to_owned()],
        denied_candidates: Vec::new(),
        refresh_refs: vec![super::support::test_ref("refresh")],
    }
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn consensus_placement_and_simulation_cover_positive_and_negative_paths() {
    // r[verify molten.consensus.replica_placement_evidence]
    // r[verify molten.testing.consensus_fault_matrix]
    // r[verify molten.testing.leaderless_experimental_fixtures]
    // r[verify molten.testing.consensus_placement_fixtures]
    let members = refs("member", 3);
    let input = placement_input(members.clone(), refs("domain", 3));
    let placement = crate::roster::consensus_placement_report(&input).expect("placement pass");
    assert_eq!(placement.decision, super::support::RAFT_DECISION_PASS);

    let unsafe_placement = crate::roster::consensus_placement_report(&crate::roster::ConsensusPlacementInput {
        fault_domain_refs: vec![super::support::test_ref("domain-shared")],
        membership_refs: Vec::new(),
        majority_reachable: false,
        latency_diagnostics: Vec::new(),
        refresh_refs: Vec::new(),
        ..input
    })
    .expect("placement deny");
    assert_eq!(unsafe_placement.decision, super::support::RAFT_DECISION_DENY);
    assert_eq!(unsafe_placement.diagnostics, vec![
        "consensus placement requires membership evidence".to_owned(),
        "consensus placement lacks majority reachability".to_owned(),
        "consensus placement lacks a fault-domain ref for every admitted member".to_owned(),
        "unsafe fault-domain concentration: 1 domains for quorum 2".to_owned(),
    ]);

    let majority_input = crate::roster::ConsensusSimulationInput {
        scenario: crate::roster::SCENARIO_MAJORITY_PROGRESS.to_owned(),
        algorithm_profile: crate::roster::CONSENSUS_PROFILE_RAFT.to_owned(),
        topology_ref: super::support::test_ref("topology"),
        membership_refs: members.clone(),
        fault_plan_ref: super::support::test_ref("fault-plan"),
        operation_ids: vec![super::support::test_ref("operation")],
        connected_replicas: members.len(),
        proposer_ref: Some(members[0].clone()),
        required_evidence_refs: vec![super::support::test_ref("raft-evidence")],
        placement_ref: Some(placement.report_ref.clone()),
        local_state_fresh: true,
        requested_read_consistency: crate::vocab::READ_CONSISTENCY_LINEARIZABLE.to_owned(),
    };
    let majority = crate::roster::run_consensus_simulation(&majority_input).expect("majority simulation");
    assert_eq!(majority.decision, super::support::RAFT_DECISION_PASS);
    assert!(majority.final_state_ref.is_some());
    let without_quorum = crate::roster::run_consensus_simulation(&crate::roster::ConsensusSimulationInput {
        connected_replicas: MINORITY_CONNECTED_REPLICAS,
        ..majority_input.clone()
    })
    .expect("majority without quorum");
    assert_eq!(without_quorum.diagnostics, vec!["missing majority quorum of 2 replicas".to_owned()]);
    assert!(without_quorum.final_state_ref.is_none());

    let minority = crate::roster::run_consensus_simulation(&crate::roster::ConsensusSimulationInput {
        scenario: crate::roster::SCENARIO_MINORITY_DENIAL.to_owned(),
        fault_plan_ref: super::support::test_ref("minority-fault"),
        connected_replicas: MINORITY_CONNECTED_REPLICAS,
        local_state_fresh: false,
        ..majority_input.clone()
    })
    .expect("minority simulation");
    assert_eq!(minority.decision, super::support::RAFT_DECISION_PASS);
    assert!(minority.final_state_ref.is_some());

    assert_stale_reads_classified(&majority_input);
    assert_leaderless_progress_requires_evidence(majority_input);
}

#[test]
fn consensus_placement_member_count_preflight_preserves_admitted_behavior() {
    let members = refs("member", crate::roster::MAX_RAFT_MEMBERS);
    let mut input = placement_input(members.clone(), refs("domain", crate::roster::MAX_RAFT_MEMBERS));
    input.latency_diagnostics = Vec::new();
    input.refresh_refs = Vec::new();
    let exact = crate::roster::consensus_placement_report(&input).expect("exactly 32 members");
    assert_eq!(exact.decision, super::support::RAFT_DECISION_PASS);
    assert_eq!(exact.admitted_members, members);
    assert!(exact.diagnostics.is_empty());

    let mut duplicate = input.clone();
    duplicate.admitted_members[1] = members[0].clone();
    let duplicate_report =
        crate::roster::consensus_placement_report(&duplicate).expect("duplicate member retains behavior");
    assert_eq!(duplicate_report.decision, super::support::RAFT_DECISION_PASS);
    assert_eq!(duplicate_report.admitted_members[0], duplicate_report.admitted_members[1]);

    let mut invalid_candidate = input.clone();
    invalid_candidate.candidate_members[0] = "invalid".to_owned();
    let error = crate::roster::consensus_placement_report(&invalid_candidate).expect_err("candidate refs checked");
    assert!(
        error
            .to_string()
            .contains("expected canonical content ref for consensus placement candidate member ref")
    );
    let mut invalid_admitted = input.clone();
    invalid_admitted.admitted_members[0] = "invalid".to_owned();
    let error = crate::roster::consensus_placement_report(&invalid_admitted).expect_err("admitted refs checked");
    assert!(
        error
            .to_string()
            .contains("expected canonical content ref for consensus placement admitted member ref")
    );

    let mut excess_admitted = input.clone();
    excess_admitted.admitted_members.push(super::support::test_ref("extra"));
    let error = crate::roster::consensus_placement_report(&excess_admitted).expect_err("33 admitted members reject");
    assert_eq!(error.to_string(), "consensus placement admitted members count 33 exceeds maximum 32");

    let mut larger_candidate_pool = input;
    larger_candidate_pool.candidate_members.push(super::support::test_ref("extra"));
    let larger_pool = crate::roster::consensus_placement_report(&larger_candidate_pool)
        .expect("33 candidates do not expand admitted");
    assert_eq!(larger_pool.decision, super::support::RAFT_DECISION_PASS);
    assert_eq!(larger_pool.admitted_members.len(), crate::roster::MAX_RAFT_MEMBERS);
}

/// A stale linearizable read is denied for freshness, and the same read at local-stale consistency
/// passes.
fn assert_stale_reads_classified(majority_input: &crate::roster::ConsensusSimulationInput) {
    let stale_input = crate::roster::ConsensusSimulationInput {
        scenario: crate::roster::SCENARIO_STALE_READ_CLASSIFICATION.to_owned(),
        fault_plan_ref: super::support::test_ref("stale-read"),
        operation_ids: Vec::new(),
        proposer_ref: None,
        local_state_fresh: false,
        ..majority_input.clone()
    };
    let stale_linearizable = crate::roster::run_consensus_simulation(&stale_input).expect("stale linearizable");
    assert_eq!(stale_linearizable.decision, super::support::RAFT_DECISION_DENY);
    assert!(stale_linearizable.diagnostics.join(";").contains("freshness"));

    let local_stale = crate::roster::run_consensus_simulation(&crate::roster::ConsensusSimulationInput {
        requested_read_consistency: crate::vocab::READ_CONSISTENCY_LOCAL_STALE.to_owned(),
        ..stale_input
    })
    .expect("local stale simulation");
    assert_eq!(local_stale.decision, super::support::RAFT_DECISION_PASS);
}

/// Leaderless experimental progress from a non-leader passes with proof and simulation evidence,
/// and is denied without it.
fn assert_leaderless_progress_requires_evidence(majority_input: crate::roster::ConsensusSimulationInput) {
    let leaderless_input = crate::roster::ConsensusSimulationInput {
        scenario: crate::roster::SCENARIO_LEADERLESS_NON_LEADER_PROGRESS.to_owned(),
        algorithm_profile: crate::roster::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL.to_owned(),
        fault_plan_ref: super::support::test_ref("leaderless-fault"),
        operation_ids: vec![super::support::test_ref("leaderless-operation")],
        proposer_ref: Some(super::support::test_ref("member-b")),
        required_evidence_refs: vec![
            super::support::test_ref("proof"),
            super::support::test_ref("simulation"),
        ],
        ..majority_input
    };
    let leaderless =
        crate::roster::run_consensus_simulation(&leaderless_input).expect("leaderless experimental simulation");
    assert_eq!(leaderless.decision, super::support::RAFT_DECISION_PASS);

    let missing_leaderless_evidence =
        crate::roster::run_consensus_simulation(&crate::roster::ConsensusSimulationInput {
            connected_replicas: EXPERIMENTAL_CONNECTED_REPLICAS,
            required_evidence_refs: Vec::new(),
            placement_ref: None,
            ..leaderless_input
        })
        .expect("leaderless missing evidence");
    assert_eq!(missing_leaderless_evidence.decision, super::support::RAFT_DECISION_DENY);
    assert!(missing_leaderless_evidence.diagnostics.join(";").contains("missing required evidence"));
}
