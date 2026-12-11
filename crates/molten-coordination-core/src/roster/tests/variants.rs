//! Consensus profiles: cluster configuration selection, manifest profiles, production denial of
//! model and experimental profiles, and non-claim boundaries.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
const EXPECTED_READ_CONSISTENCY_MODE_COUNT: usize = 2;

fn manifest_input() -> crate::roster::RaftGroupManifestInput {
    crate::roster::RaftGroupManifestInput {
        group_id: crate::roster::DEFAULT_GROUP_ID.to_owned(),
        members: vec![
            super::support::test_ref("member-a"),
            super::support::test_ref("member-b"),
            super::support::test_ref("member-c"),
        ],
        state_machine: crate::roster::CONTROL_REGISTRY_STATE_MACHINE.to_owned(),
        command_schemas: crate::roster::allowed_command_schemas().iter().map(|value| (*value).to_owned()).collect(),
        read_mode: crate::roster::READ_MODE_READ_INDEX.to_owned(),
        snapshot_policy_ref: super::support::test_ref("snapshot-policy"),
        policy_refs: vec![super::support::test_ref("policy")],
        resource_refs: vec![super::support::test_ref("resource")],
    }
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn cluster_consensus_config_selects_manifest_profile_and_denies_unknowns() {
    // r[verify molten.consensus.cluster_config_selection]
    let input = manifest_input();
    let raft_config = crate::roster::ClusterConsensusConfig {
        algorithm_profile: crate::roster::CONSENSUS_PROFILE_RAFT.to_owned(),
        profile_version: Some(crate::roster::CONSENSUS_PROFILE_VERSION_RAFT.to_owned()),
        placement_ref: Some(super::support::test_ref("cluster-raft-placement")),
        required_evidence_refs: vec![super::support::test_ref("cluster-raft-evidence")],
    };
    let raft_manifest_value = crate::roster::raft_group_manifest_value_with_cluster_config(&input, &raft_config)
        .expect("configured raft manifest");
    let raft_manifest = crate::roster::parse_raft_group_manifest(&raft_manifest_value).expect("configured raft parse");
    assert_eq!(raft_manifest.algorithm_profile, crate::roster::CONSENSUS_PROFILE_RAFT);
    assert_eq!(raft_manifest.admitted_profile_version, crate::roster::CONSENSUS_PROFILE_VERSION_RAFT);
    assert_eq!(raft_manifest.placement_ref, raft_config.placement_ref);
    assert_eq!(raft_manifest.required_evidence_refs, raft_config.required_evidence_refs);
    let runtime = crate::roster::new_control_registry_runtime(&raft_manifest_value).expect("configured raft runtime");
    assert_eq!(runtime.manifest.algorithm_profile, crate::roster::CONSENSUS_PROFILE_RAFT);

    let leaderless_config = crate::roster::ClusterConsensusConfig {
        algorithm_profile: crate::roster::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL.to_owned(),
        profile_version: Some(crate::roster::CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL.to_owned()),
        placement_ref: Some(super::support::test_ref("cluster-leaderless-placement")),
        required_evidence_refs: vec![
            super::support::test_ref("leaderless-proof"),
            super::support::test_ref("leaderless-simulation"),
        ],
    };
    let leaderless_manifest_value =
        crate::roster::raft_group_manifest_value_with_cluster_config(&input, &leaderless_config)
            .expect("leaderless manifest");
    let leaderless_manifest =
        crate::roster::parse_raft_group_manifest(&leaderless_manifest_value).expect("leaderless parse");
    assert_eq!(leaderless_manifest.algorithm_profile, crate::roster::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL);
    assert_eq!(leaderless_manifest.production_status, crate::roster::PRODUCTION_STATUS_EXPERIMENTAL);
    let denied = crate::roster::new_control_registry_production_runtime(&leaderless_manifest_value)
        .expect_err("leaderless denied");
    assert!(denied.to_string().contains("not admitted for production runtime"));

    let unknown_config = crate::roster::ClusterConsensusConfig {
        algorithm_profile: "raftt".to_owned(),
        ..crate::roster::ClusterConsensusConfig::default()
    };
    let unknown_error = crate::roster::raft_group_manifest_value_with_cluster_config(&input, &unknown_config)
        .expect_err("unknown profile denied");
    assert_eq!(unknown_error.to_string(), "unsupported consensus algorithm profile raftt");
}

#[test]
fn cluster_consensus_config_validates_versions_and_refs() {
    crate::roster::validate_cluster_consensus_config(&crate::roster::ClusterConsensusConfig::default())
        .expect("default config");
    let empty_version = crate::roster::ClusterConsensusConfig {
        profile_version: Some(String::new()),
        ..crate::roster::ClusterConsensusConfig::default()
    };
    let error = crate::roster::validate_cluster_consensus_config(&empty_version).expect_err("empty version");
    assert_eq!(error.to_string(), "cluster consensus profile version must not be empty");
    let bad_placement = crate::roster::ClusterConsensusConfig {
        placement_ref: Some("placement".to_owned()),
        ..crate::roster::ClusterConsensusConfig::default()
    };
    let error = crate::roster::validate_cluster_consensus_config(&bad_placement).expect_err("bad placement ref");
    assert_eq!(
        error.to_string(),
        "expected canonical content ref for cluster consensus placement ref, got placement: invalid harness artifact: content ref must start with blake3:, got placement"
    );
}

#[test]
fn consensus_profiles_and_non_claims_are_fail_closed() {
    // r[verify molten.consensus.algorithm_profile_manifest]
    // r[verify molten.consensus.leaderless_profile_boundary]
    // r[verify molten.consensus.non_claim_boundaries]
    let manifest_value = crate::roster::control_registry_fixture_manifest_value().expect("manifest");
    let manifest = crate::roster::parse_raft_group_manifest(&manifest_value).expect("parse manifest");
    assert_eq!(manifest.algorithm_profile, crate::roster::CONSENSUS_PROFILE_RAFT);
    assert_eq!(manifest.production_status, crate::roster::PRODUCTION_STATUS_MODEL_ONLY);
    assert_eq!(manifest.read_consistency_support.len(), EXPECTED_READ_CONSISTENCY_MODE_COUNT);
    assert!(manifest.placement_ref.is_some());
    assert_eq!(super::support::fixture_runtime().manifest, manifest);

    let leaderless_profile = crate::roster::leaderless_experimental_algorithm_profile_input(
        vec![super::support::test_ref("membership-policy")],
        Some(super::support::test_ref("placement")),
        vec![
            super::support::test_ref("proof"),
            super::support::test_ref("simulation"),
        ],
    );
    let leaderless_manifest =
        crate::roster::raft_group_manifest_value_with_profile(&manifest_input(), &leaderless_profile)
            .expect("leaderless manifest");
    let leaderless_runtime =
        crate::roster::new_control_registry_production_runtime(&leaderless_manifest).expect_err("leaderless denied");
    assert!(leaderless_runtime.to_string().contains("not admitted for production runtime"));

    let without_evidence = crate::roster::leaderless_experimental_algorithm_profile_input(
        Vec::new(),
        Some(super::support::test_ref("placement")),
        Vec::new(),
    );
    let error = crate::roster::raft_group_manifest_value_with_profile(&manifest_input(), &without_evidence)
        .expect_err("no evidence");
    assert_eq!(
        error.to_string(),
        "leaderless experimental profile requires proof policy simulation placement and membership evidence"
    );

    let claim = crate::roster::consensus_claim_boundary_receipt(&crate::roster::ConsensusClaimBoundaryInput {
        group_ref: manifest.manifest_ref.clone(),
        claim: "byzantine-tolerance".to_owned(),
        evidence_refs: vec![super::support::test_ref("evidence")],
    })
    .expect("claim boundary");
    assert_eq!(claim.decision, super::support::RAFT_DECISION_DENY);
    assert!(claim.diagnostics.join(";").contains("Byzantine"));
    let supported = crate::roster::consensus_claim_boundary_receipt(&crate::roster::ConsensusClaimBoundaryInput {
        group_ref: manifest.manifest_ref,
        claim: "control-plane-consensus".to_owned(),
        evidence_refs: vec![super::support::test_ref("evidence")],
    })
    .expect("supported claim");
    assert_eq!(supported.decision, "pass");
    assert!(supported.diagnostics.is_empty());
}
