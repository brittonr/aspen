//! Consensus profiles: cluster configuration selection, manifest profiles, production denial of
//! model and experimental profiles, and non-claim boundaries.

use crate::registry::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL;
use crate::registry::CONSENSUS_PROFILE_RAFT;
use crate::registry::CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL;
use crate::registry::CONSENSUS_PROFILE_VERSION_RAFT;
use crate::registry::CONTROL_REGISTRY_STATE_MACHINE;
use crate::registry::ClusterConsensusConfig;
use crate::registry::ConsensusClaimBoundaryInput;
use crate::registry::DEFAULT_GROUP_ID;
use crate::registry::PRODUCTION_STATUS_EXPERIMENTAL;
use crate::registry::PRODUCTION_STATUS_MODEL_ONLY;
use crate::registry::READ_MODE_READ_INDEX;
use crate::registry::RaftGroupManifestInput;
use crate::registry::allowed_command_schemas;
use crate::registry::consensus_claim_boundary_receipt;
use crate::registry::control_registry_fixture_manifest_value;
use crate::registry::leaderless_experimental_algorithm_profile_input;
use crate::registry::new_control_registry_production_runtime;
use crate::registry::new_control_registry_runtime;
use crate::registry::parse_raft_group_manifest;
use crate::registry::raft_group_manifest_value_with_cluster_config;
use crate::registry::raft_group_manifest_value_with_profile;
use crate::registry::validate_cluster_consensus_config;

const EXPECTED_READ_CONSISTENCY_MODE_COUNT: usize = 2;

fn manifest_input() -> RaftGroupManifestInput {
    RaftGroupManifestInput {
        group_id: DEFAULT_GROUP_ID.to_owned(),
        members: vec![
            super::support::test_ref("member-a"),
            super::support::test_ref("member-b"),
            super::support::test_ref("member-c"),
        ],
        state_machine: CONTROL_REGISTRY_STATE_MACHINE.to_owned(),
        command_schemas: allowed_command_schemas().iter().map(|value| (*value).to_owned()).collect(),
        read_mode: READ_MODE_READ_INDEX.to_owned(),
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
    let raft_config = ClusterConsensusConfig {
        algorithm_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        profile_version: Some(CONSENSUS_PROFILE_VERSION_RAFT.to_owned()),
        placement_ref: Some(super::support::test_ref("cluster-raft-placement")),
        required_evidence_refs: vec![super::support::test_ref("cluster-raft-evidence")],
    };
    let raft_manifest_value =
        raft_group_manifest_value_with_cluster_config(&input, &raft_config).expect("configured raft manifest");
    let raft_manifest = parse_raft_group_manifest(&raft_manifest_value).expect("configured raft parse");
    assert_eq!(raft_manifest.algorithm_profile, CONSENSUS_PROFILE_RAFT);
    assert_eq!(raft_manifest.admitted_profile_version, CONSENSUS_PROFILE_VERSION_RAFT);
    assert_eq!(raft_manifest.placement_ref, raft_config.placement_ref);
    assert_eq!(raft_manifest.required_evidence_refs, raft_config.required_evidence_refs);
    let runtime = new_control_registry_runtime(&raft_manifest_value).expect("configured raft runtime");
    assert_eq!(runtime.manifest.algorithm_profile, CONSENSUS_PROFILE_RAFT);

    let leaderless_config = ClusterConsensusConfig {
        algorithm_profile: CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL.to_owned(),
        profile_version: Some(CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL.to_owned()),
        placement_ref: Some(super::support::test_ref("cluster-leaderless-placement")),
        required_evidence_refs: vec![
            super::support::test_ref("leaderless-proof"),
            super::support::test_ref("leaderless-simulation"),
        ],
    };
    let leaderless_manifest_value =
        raft_group_manifest_value_with_cluster_config(&input, &leaderless_config).expect("leaderless manifest");
    let leaderless_manifest = parse_raft_group_manifest(&leaderless_manifest_value).expect("leaderless parse");
    assert_eq!(leaderless_manifest.algorithm_profile, CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL);
    assert_eq!(leaderless_manifest.production_status, PRODUCTION_STATUS_EXPERIMENTAL);
    let denied = new_control_registry_production_runtime(&leaderless_manifest_value).expect_err("leaderless denied");
    assert!(denied.to_string().contains("not admitted for production runtime"));

    let unknown_config = ClusterConsensusConfig {
        algorithm_profile: "raftt".to_owned(),
        ..ClusterConsensusConfig::default()
    };
    let unknown_error =
        raft_group_manifest_value_with_cluster_config(&input, &unknown_config).expect_err("unknown profile denied");
    assert_eq!(unknown_error.to_string(), "unsupported consensus algorithm profile raftt");
}

#[test]
fn cluster_consensus_config_validates_versions_and_refs() {
    validate_cluster_consensus_config(&ClusterConsensusConfig::default()).expect("default config");
    let empty_version = ClusterConsensusConfig {
        profile_version: Some(String::new()),
        ..ClusterConsensusConfig::default()
    };
    let error = validate_cluster_consensus_config(&empty_version).expect_err("empty version");
    assert_eq!(error.to_string(), "cluster consensus profile version must not be empty");
    let bad_placement = ClusterConsensusConfig {
        placement_ref: Some("placement".to_owned()),
        ..ClusterConsensusConfig::default()
    };
    let error = validate_cluster_consensus_config(&bad_placement).expect_err("bad placement ref");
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
    let manifest_value = control_registry_fixture_manifest_value().expect("manifest");
    let manifest = parse_raft_group_manifest(&manifest_value).expect("parse manifest");
    assert_eq!(manifest.algorithm_profile, CONSENSUS_PROFILE_RAFT);
    assert_eq!(manifest.production_status, PRODUCTION_STATUS_MODEL_ONLY);
    assert_eq!(manifest.read_consistency_support.len(), EXPECTED_READ_CONSISTENCY_MODE_COUNT);
    assert!(manifest.placement_ref.is_some());
    assert_eq!(super::support::fixture_runtime().manifest, manifest);

    let leaderless_profile = leaderless_experimental_algorithm_profile_input(
        vec![super::support::test_ref("membership-policy")],
        Some(super::support::test_ref("placement")),
        vec![
            super::support::test_ref("proof"),
            super::support::test_ref("simulation"),
        ],
    );
    let leaderless_manifest =
        raft_group_manifest_value_with_profile(&manifest_input(), &leaderless_profile).expect("leaderless manifest");
    let leaderless_runtime =
        new_control_registry_production_runtime(&leaderless_manifest).expect_err("leaderless denied");
    assert!(leaderless_runtime.to_string().contains("not admitted for production runtime"));

    let without_evidence = leaderless_experimental_algorithm_profile_input(
        Vec::new(),
        Some(super::support::test_ref("placement")),
        Vec::new(),
    );
    let error = raft_group_manifest_value_with_profile(&manifest_input(), &without_evidence).expect_err("no evidence");
    assert_eq!(
        error.to_string(),
        "leaderless experimental profile requires proof policy simulation placement and membership evidence"
    );

    let claim = consensus_claim_boundary_receipt(&ConsensusClaimBoundaryInput {
        group_ref: manifest.manifest_ref.clone(),
        claim: "byzantine-tolerance".to_owned(),
        evidence_refs: vec![super::support::test_ref("evidence")],
    })
    .expect("claim boundary");
    assert_eq!(claim.decision, super::support::RAFT_DECISION_DENY);
    assert!(claim.diagnostics.join(";").contains("Byzantine"));
    let supported = consensus_claim_boundary_receipt(&ConsensusClaimBoundaryInput {
        group_ref: manifest.manifest_ref,
        claim: "control-plane-consensus".to_owned(),
        evidence_refs: vec![super::support::test_ref("evidence")],
    })
    .expect("supported claim");
    assert_eq!(supported.decision, "pass");
    assert!(supported.diagnostics.is_empty());
}
