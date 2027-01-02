//! Consensus algorithm profiles: the built-in raft and leaderless-experimental profiles, the
//! cluster configuration that selects one, and the checks every profile must pass.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusAlgorithmProfileInput {
    pub algorithm_profile: String,
    pub admitted_profile_version: String,
    pub read_consistency_support: Vec<String>,
    pub quorum_rule: String,
    pub membership_policy_refs: Vec<String>,
    pub placement_ref: Option<String>,
    pub fault_model_caveats: Vec<String>,
    pub required_evidence_refs: Vec<String>,
}

/// The cluster's consensus selection. The `molten` shell deserializes its configuration into this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterConsensusConfig {
    pub algorithm_profile: String,
    pub profile_version: Option<String>,
    pub placement_ref: Option<String>,
    pub required_evidence_refs: Vec<String>,
}

impl Default for ClusterConsensusConfig {
    fn default() -> Self {
        Self {
            algorithm_profile: super::CONSENSUS_PROFILE_RAFT.to_owned(),
            profile_version: Some(super::CONSENSUS_PROFILE_VERSION_RAFT.to_owned()),
            placement_ref: None,
            required_evidence_refs: Vec::new(),
        }
    }
}

fn profile_read_consistency_support() -> Vec<String> {
    vec![
        crate::vocab::READ_CONSISTENCY_LINEARIZABLE.to_owned(),
        crate::vocab::READ_CONSISTENCY_LOCAL_STALE.to_owned(),
    ]
}

// r[impl molten.consensus.algorithm_profile_manifest]
pub fn default_raft_algorithm_profile_input(
    input: &super::types::RaftGroupManifestInput,
) -> ConsensusAlgorithmProfileInput {
    ConsensusAlgorithmProfileInput {
        algorithm_profile: super::CONSENSUS_PROFILE_RAFT.to_owned(),
        admitted_profile_version: super::CONSENSUS_PROFILE_VERSION_RAFT.to_owned(),
        read_consistency_support: profile_read_consistency_support(),
        quorum_rule: super::QUORUM_RULE_MAJORITY_READ_INDEX.to_owned(),
        membership_policy_refs: input.policy_refs.clone(),
        placement_ref: Some(super::synthetic_ref("raft-placement")),
        fault_model_caveats: default_consensus_caveats(),
        required_evidence_refs: vec![input.snapshot_policy_ref.clone()],
    }
}

// r[impl molten.consensus.leaderless_profile_boundary]
pub fn leaderless_experimental_algorithm_profile_input(
    membership_policy_refs: Vec<String>,
    placement_ref: Option<String>,
    required_evidence_refs: Vec<String>,
) -> ConsensusAlgorithmProfileInput {
    ConsensusAlgorithmProfileInput {
        algorithm_profile: super::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL.to_owned(),
        admitted_profile_version: super::CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL.to_owned(),
        read_consistency_support: profile_read_consistency_support(),
        quorum_rule: super::QUORUM_RULE_LEADERLESS_MAJORITY.to_owned(),
        membership_policy_refs,
        placement_ref,
        fault_model_caveats: default_consensus_caveats(),
        required_evidence_refs,
    }
}

// r[impl molten.consensus.cluster_config_selection]
pub fn validate_cluster_consensus_config(config: &ClusterConsensusConfig) -> super::denial::Result<()> {
    super::screening::validate_algorithm_name(&config.algorithm_profile)?;
    if let Some(profile_version) = &config.profile_version {
        super::screening::validate_non_empty(
            profile_version,
            crate::roster::screening::RegistryLabel("cluster consensus profile version"),
        )?;
    }
    if let Some(placement_ref) = &config.placement_ref {
        super::screening::require_ref(
            placement_ref,
            crate::roster::screening::RegistryLabel("cluster consensus placement ref"),
        )?;
    }
    super::screening::validate_refs(&config.required_evidence_refs, "cluster consensus required evidence ref")
}

// r[impl molten.consensus.cluster_config_selection]
pub fn consensus_algorithm_profile_from_cluster_config(
    input: &super::types::RaftGroupManifestInput,
    config: &ClusterConsensusConfig,
) -> super::denial::Result<ConsensusAlgorithmProfileInput> {
    validate_cluster_consensus_config(config)?;
    let profile = match config.algorithm_profile.as_str() {
        super::CONSENSUS_PROFILE_RAFT => raft_algorithm_profile_from_cluster_config(input, config),
        super::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL => {
            leaderless_algorithm_profile_from_cluster_config(input, config)
        }
        value => {
            return Err(super::screening::unsupported(
                crate::roster::screening::RegistryLabel("consensus algorithm profile"),
                value,
            ));
        }
    };
    validate_consensus_algorithm_profile(&profile)?;
    Ok(profile)
}

fn raft_algorithm_profile_from_cluster_config(
    input: &super::types::RaftGroupManifestInput,
    config: &ClusterConsensusConfig,
) -> ConsensusAlgorithmProfileInput {
    let mut profile = default_raft_algorithm_profile_input(input);
    if let Some(profile_version) = &config.profile_version {
        profile.admitted_profile_version.clone_from(profile_version);
    }
    if let Some(placement_ref) = &config.placement_ref {
        profile.placement_ref = Some(placement_ref.clone());
    }
    if !config.required_evidence_refs.is_empty() {
        profile.required_evidence_refs.clone_from(&config.required_evidence_refs);
    }
    profile
}

fn leaderless_algorithm_profile_from_cluster_config(
    input: &super::types::RaftGroupManifestInput,
    config: &ClusterConsensusConfig,
) -> ConsensusAlgorithmProfileInput {
    let mut profile = leaderless_experimental_algorithm_profile_input(
        input.policy_refs.clone(),
        config.placement_ref.clone(),
        config.required_evidence_refs.clone(),
    );
    if let Some(profile_version) = &config.profile_version {
        profile.admitted_profile_version.clone_from(profile_version);
    }
    profile
}

pub(crate) fn validate_consensus_algorithm_profile(
    profile: &ConsensusAlgorithmProfileInput,
) -> super::denial::Result<()> {
    super::screening::validate_non_empty(
        &profile.algorithm_profile,
        crate::roster::screening::RegistryLabel("consensus algorithm profile"),
    )?;
    super::screening::validate_non_empty(
        &profile.admitted_profile_version,
        crate::roster::screening::RegistryLabel("consensus profile version"),
    )?;
    super::screening::validate_non_empty(
        &profile.quorum_rule,
        crate::roster::screening::RegistryLabel("consensus quorum rule"),
    )?;
    super::screening::validate_read_consistency_support(&profile.read_consistency_support)?;
    if !profile
        .read_consistency_support
        .iter()
        .any(|mode| mode == crate::vocab::READ_CONSISTENCY_LINEARIZABLE)
    {
        return Err(super::denial::RegistryError::Denied("consensus profile must support linearizable reads"));
    }
    super::screening::validate_refs(&profile.membership_policy_refs, "consensus membership policy ref")?;
    super::screening::validate_refs(&profile.required_evidence_refs, "consensus required evidence ref")?;
    super::screening::validate_caveats(&profile.fault_model_caveats)?;
    let placement = profile
        .placement_ref
        .as_deref()
        .ok_or(super::denial::RegistryError::Denied("consensus manifest requires placement ref"))?;
    super::screening::require_ref(placement, crate::roster::screening::RegistryLabel("consensus placement ref"))?;
    debug_assert!(!profile.algorithm_profile.is_empty());
    debug_assert!(!placement.is_empty());
    match profile.algorithm_profile.as_str() {
        super::CONSENSUS_PROFILE_RAFT => validate_raft_consensus_profile(profile),
        super::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL => validate_leaderless_consensus_profile(profile),
        value => Err(super::screening::unsupported(
            crate::roster::screening::RegistryLabel("consensus algorithm profile"),
            value,
        )),
    }
}

fn validate_raft_consensus_profile(profile: &ConsensusAlgorithmProfileInput) -> super::denial::Result<()> {
    if profile.admitted_profile_version != super::CONSENSUS_PROFILE_VERSION_RAFT {
        return Err(super::denial::RegistryError::Denied("raft consensus profile version mismatch"));
    }
    if profile.quorum_rule != super::QUORUM_RULE_MAJORITY_READ_INDEX {
        return Err(super::denial::RegistryError::Denied("raft consensus profile must use majority read-index quorum"));
    }
    Ok(())
}

fn validate_leaderless_consensus_profile(profile: &ConsensusAlgorithmProfileInput) -> super::denial::Result<()> {
    if profile.admitted_profile_version != super::CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL {
        return Err(super::denial::RegistryError::Denied("leaderless experimental profile version mismatch"));
    }
    if profile.quorum_rule != super::QUORUM_RULE_LEADERLESS_MAJORITY {
        return Err(super::denial::RegistryError::Denied(
            "leaderless experimental profile must use leaderless majority quorum",
        ));
    }
    if profile.required_evidence_refs.is_empty() {
        return Err(super::denial::RegistryError::Denied(
            "leaderless experimental profile requires proof policy simulation placement and membership evidence",
        ));
    }
    Ok(())
}

pub(crate) fn default_consensus_caveats() -> Vec<String> {
    vec![
        "no-byzantine-tolerance".to_owned(),
        "not-a-general-purpose-database".to_owned(),
        "no-ordinary-actor-traffic".to_owned(),
        "no-lease-reads-without-timing-policy".to_owned(),
    ]
}

// r[impl molten.consensus.scope]
pub(crate) fn manifest_checks(profile: &ConsensusAlgorithmProfileInput) -> [(&'static str, &'static str); 7] {
    let profile_check = match profile.algorithm_profile.as_str() {
        super::CONSENSUS_PROFILE_RAFT | super::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL => "diagnostic",
        _ => "fail",
    };
    [
        ("explicit-consistency-group", "pass"),
        ("explicit-command-schemas", "pass"),
        ("read-index-default", "pass"),
        ("algorithm-profile-declared", "pass"),
        ("linearizable-read-supported", "pass"),
        ("placement-ref-bound", "pass"),
        ("production-profile", profile_check),
    ]
}

pub(crate) fn consensus_production_status(profile: &str) -> &'static str {
    match profile {
        super::CONSENSUS_PROFILE_RAFT => super::PRODUCTION_STATUS_MODEL_ONLY,
        super::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL => super::PRODUCTION_STATUS_EXPERIMENTAL,
        _ => "unsupported",
    }
}
