//! Raft group manifests: the group, its members and command schemas, and its consensus profile.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub fn raft_group_manifest_value(
    input: &super::types::RaftGroupManifestInput,
) -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    raft_group_manifest_value_with_profile(input, &super::tuning::default_raft_algorithm_profile_input(input))
}

// r[impl molten.consensus.cluster_config_selection]
pub fn raft_group_manifest_value_with_cluster_config(
    input: &super::types::RaftGroupManifestInput,
    config: &super::tuning::ClusterConsensusConfig,
) -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    let profile = super::tuning::consensus_algorithm_profile_from_cluster_config(input, config)?;
    raft_group_manifest_value_with_profile(input, &profile)
}

// r[impl molten.consensus.algorithm_profile_manifest]
pub fn raft_group_manifest_value_with_profile(
    input: &super::types::RaftGroupManifestInput,
    profile: &super::tuning::ConsensusAlgorithmProfileInput,
) -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    validate_manifest_input(input)?;
    super::tuning::validate_consensus_algorithm_profile(profile)?;
    debug_assert!(!input.group_id.is_empty());
    debug_assert!(!profile.algorithm_profile.is_empty());
    Ok(molten_preserves_core::build::record("raft-group-manifest-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RAFT_GROUP_MANIFEST_SCHEMA),
        molten_preserves_core::build::record("group-id", vec![molten_preserves_core::build::string(&input.group_id)]),
        molten_preserves_core::build::record("members", vec![molten_preserves_core::build::refs_sequence(
            &input.members,
        )]),
        molten_preserves_core::build::record("state-machine", vec![molten_preserves_core::build::string(
            &input.state_machine,
        )]),
        molten_preserves_core::build::record("command-schemas", vec![molten_preserves_core::build::refs_sequence(
            &input.command_schemas,
        )]),
        molten_preserves_core::build::record("read-mode", vec![molten_preserves_core::build::string(&input.read_mode)]),
        molten_preserves_core::build::record("snapshot-policy", vec![molten_preserves_core::build::string(
            &input.snapshot_policy_ref,
        )]),
        molten_preserves_core::build::record("policy", vec![molten_preserves_core::build::refs_sequence(
            &input.policy_refs,
        )]),
        molten_preserves_core::build::record("resource", vec![molten_preserves_core::build::refs_sequence(
            &input.resource_refs,
        )]),
        molten_preserves_core::build::record("algorithm-profile", vec![molten_preserves_core::build::string(
            &profile.algorithm_profile,
        )]),
        molten_preserves_core::build::record("profile-version", vec![molten_preserves_core::build::string(
            &profile.admitted_profile_version,
        )]),
        molten_preserves_core::build::record("read-consistency-support", vec![
            molten_preserves_core::build::refs_sequence(&profile.read_consistency_support),
        ]),
        molten_preserves_core::build::record("quorum-rule", vec![molten_preserves_core::build::string(
            &profile.quorum_rule,
        )]),
        molten_preserves_core::build::record("membership-policy", vec![molten_preserves_core::build::refs_sequence(
            &profile.membership_policy_refs,
        )]),
        molten_preserves_core::build::record("placement", vec![molten_preserves_core::build::optional_ref_value(
            profile.placement_ref.as_deref(),
        )]),
        molten_preserves_core::build::record("fault-model-caveats", vec![molten_preserves_core::build::refs_sequence(
            &profile.fault_model_caveats,
        )]),
        molten_preserves_core::build::record("required-evidence", vec![molten_preserves_core::build::refs_sequence(
            &profile.required_evidence_refs,
        )]),
        molten_preserves_core::build::checks_value(&super::tuning::manifest_checks(profile)),
    ]))
}

fn validate_manifest_input(input: &super::types::RaftGroupManifestInput) -> super::denial::Result<()> {
    super::screening::validate_group_id(&input.group_id)?;
    super::screening::validate_refs(&input.members, "raft member ref")?;
    super::screening::validate_non_empty(
        &input.state_machine,
        crate::roster::screening::RegistryLabel("raft state machine"),
    )?;
    super::screening::validate_command_schema_list(&input.command_schemas)?;
    super::screening::validate_read_mode(&input.read_mode)?;
    super::screening::require_ref(
        &input.snapshot_policy_ref,
        crate::roster::screening::RegistryLabel("raft snapshot policy ref"),
    )?;
    super::screening::validate_refs(&input.policy_refs, "raft policy ref")?;
    super::screening::validate_refs(&input.resource_refs, "raft resource ref")?;
    debug_assert!(!input.group_id.is_empty());
    debug_assert!(!input.state_machine.is_empty());
    super::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: input.members.len(),
            maximum: super::MAX_RAFT_MEMBERS,
        },
        "raft members",
    )
}

pub fn parse_raft_group_manifest(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::RaftGroupManifest> {
    let fields = super::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("raft-group-manifest-v1"),
        super::RAFT_GROUP_MANIFEST_FIELD_COUNT,
        "expected <raft-group-manifest-v1 ...> with explicit profile",
    )?;
    super::columns::require_schema(
        &fields[0],
        molten_preserves_core::schema::RAFT_GROUP_MANIFEST_SCHEMA,
        crate::roster::screening::RegistryLabel("raft group manifest schema"),
    )?;
    let group = parse_manifest_group(fields)?;
    let profile = parse_manifest_profile(fields)?;
    super::tuning::validate_consensus_algorithm_profile(&profile)?;
    super::columns::require_check(
        &super::columns::parse_checks(&fields[17])?,
        "algorithm-profile-declared",
        crate::roster::screening::RegistryLabel("raft group manifest"),
    )?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(super::RAFT_GROUP_MANIFEST_FIELD_COUNT));
    debug_assert!(!group.group_id.is_empty());
    Ok(super::types::RaftGroupManifest {
        manifest_ref: molten_preserves_core::build::canonical_hash(value),
        group_id: group.group_id,
        members: group.members,
        state_machine: group.state_machine,
        command_schemas: group.command_schemas,
        read_mode: group.read_mode,
        snapshot_policy_ref: group.snapshot_policy_ref,
        policy_refs: group.policy_refs,
        resource_refs: group.resource_refs,
        production_status: super::tuning::consensus_production_status(&profile.algorithm_profile).to_owned(),
        algorithm_profile: profile.algorithm_profile,
        admitted_profile_version: profile.admitted_profile_version,
        read_consistency_support: profile.read_consistency_support,
        quorum_rule: profile.quorum_rule,
        membership_policy_refs: profile.membership_policy_refs,
        placement_ref: profile.placement_ref,
        fault_model_caveats: profile.fault_model_caveats,
        required_evidence_refs: profile.required_evidence_refs,
        value: value.clone(),
    })
}

/// Fields 1 through 8 of a manifest: the group without its profile.
fn parse_manifest_group(
    fields: &[molten_preserves_core::model::PackedValue],
) -> super::denial::Result<super::types::RaftGroupManifestInput> {
    let group_id = super::columns::record_string(&fields[1], "group-id")?;
    super::screening::validate_group_id(&group_id)?;
    let members = super::columns::parse_string_sequence(&fields[2], "members")?;
    super::screening::validate_refs(&members, "raft member ref")?;
    let state_machine = super::columns::record_string(&fields[3], "state-machine")?;
    let command_schemas = super::columns::parse_string_sequence(&fields[4], "command-schemas")?;
    super::screening::validate_command_schema_list(&command_schemas)?;
    let read_mode = super::columns::record_string(&fields[5], "read-mode")?;
    super::screening::validate_read_mode(&read_mode)?;
    debug_assert!(!group_id.is_empty());
    debug_assert!(!read_mode.is_empty());
    Ok(super::types::RaftGroupManifestInput {
        group_id,
        members,
        state_machine,
        command_schemas,
        read_mode,
        snapshot_policy_ref: super::columns::record_ref(&fields[6], "snapshot-policy")?,
        policy_refs: super::columns::parse_ref_sequence(&fields[7], "policy")?,
        resource_refs: super::columns::parse_ref_sequence(&fields[8], "resource")?,
    })
}

/// Fields 9 through 16 of a manifest: its consensus profile.
fn parse_manifest_profile(
    fields: &[molten_preserves_core::model::PackedValue],
) -> super::denial::Result<super::tuning::ConsensusAlgorithmProfileInput> {
    Ok(super::tuning::ConsensusAlgorithmProfileInput {
        algorithm_profile: super::columns::record_string(&fields[9], "algorithm-profile")?,
        admitted_profile_version: super::columns::record_string(&fields[10], "profile-version")?,
        read_consistency_support: super::columns::parse_string_sequence(&fields[11], "read-consistency-support")?,
        quorum_rule: super::columns::record_string(&fields[12], "quorum-rule")?,
        membership_policy_refs: super::columns::parse_ref_sequence(&fields[13], "membership-policy")?,
        placement_ref: super::columns::record_optional_ref(&fields[14], "placement")?,
        fault_model_caveats: super::columns::parse_string_sequence(&fields[15], "fault-model-caveats")?,
        required_evidence_refs: super::columns::parse_ref_sequence(&fields[16], "required-evidence")?,
    })
}
