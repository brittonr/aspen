//! Engine descriptors and the default engine registry: the in-process raft engine, the live
//! replicated raft engine, the leaderless diagnostic engine, and a disabled fixture engine.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) struct ConsensusEngineDescriptorInput<'a> {
    pub(super) profile_id: &'a str,
    pub(super) profile_version: &'a str,
    pub(super) implementation_id: &'a str,
    pub(super) enabled: bool,
    pub(super) supported_read_consistency_modes: &'a [&'a str],
    pub(super) capabilities: &'a [&'a str],
    pub(super) currentness_evidence_classes: &'a [&'a str],
    pub(super) membership_capabilities: &'a [&'a str],
    pub(super) production_admission_status: &'a str,
    pub(super) required_evidence_refs: Vec<String>,
    pub(super) conformance_receipt_refs: Vec<String>,
    pub(super) caveats: Vec<String>,
}

// r[impl molten.consensus.engine_registry]
pub fn default_consensus_engine_registry() -> crate::roster::denial::Result<super::types::ConsensusEngineRegistry> {
    let entries = [
        default_raft_engine_descriptor()?,
        super::cohort::live_raft_engine_descriptor()?,
        leaderless_experimental_engine_descriptor()?,
        disabled_fixture_engine_descriptor()?,
    ];
    parse_consensus_engine_registry(&consensus_engine_registry_value(&entries)?)
}

// r[impl molten.fabric_consistency.production_admission]
pub fn default_raft_engine_descriptor() -> crate::roster::denial::Result<super::types::ConsensusEngineDescriptor> {
    let mut caveats = crate::roster::tuning::default_consensus_caveats();
    caveats.push("in-process-model-does-not-prove-live-quorum".to_owned());
    descriptor(&ConsensusEngineDescriptorInput {
        profile_id: crate::roster::CONSENSUS_PROFILE_RAFT,
        profile_version: crate::roster::CONSENSUS_PROFILE_VERSION_RAFT,
        implementation_id: "in-process-raft-control-registry-v1",
        enabled: true,
        supported_read_consistency_modes: &[
            crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED,
            crate::vocab::READ_CONSISTENCY_LOCAL_STALE,
        ],
        capabilities: &[
            super::ENGINE_CAPABILITY_PROPOSAL,
            super::ENGINE_CAPABILITY_LOCAL_COMMITTED_READ,
            super::ENGINE_CAPABILITY_LOCAL_STALE_READ,
            super::ENGINE_CAPABILITY_SNAPSHOT,
            super::ENGINE_CAPABILITY_RECOVERY,
            super::ENGINE_CAPABILITY_MEMBERSHIP_CONFIG,
            super::ENGINE_CAPABILITY_PLACEMENT_VALIDATION,
            super::ENGINE_CAPABILITY_READBACK_SUMMARY,
            super::ENGINE_CAPABILITY_SWITCHOVER,
        ],
        currentness_evidence_classes: &[super::CURRENTNESS_CLASS_LOCAL_COMMIT],
        membership_capabilities: &[
            super::MEMBERSHIP_CAPABILITY_JOINT_CONSENSUS,
            super::MEMBERSHIP_CAPABILITY_DENY_UNSUPPORTED,
        ],
        production_admission_status: crate::roster::PRODUCTION_STATUS_MODEL_ONLY,
        required_evidence_refs: vec![
            crate::roster::synthetic_ref("raft-pure-transition-model-evidence"),
            crate::roster::synthetic_ref("raft-deterministic-simulation-evidence"),
            crate::roster::synthetic_ref("raft-placement-model-evidence"),
            crate::roster::synthetic_ref("raft-membership-model-evidence"),
        ],
        conformance_receipt_refs: vec![crate::roster::synthetic_ref("raft-model-conformance-receipt")],
        caveats,
    })
}

fn leaderless_experimental_engine_descriptor() -> crate::roster::denial::Result<super::types::ConsensusEngineDescriptor>
{
    descriptor(&ConsensusEngineDescriptorInput {
        profile_id: crate::roster::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL,
        profile_version: crate::roster::CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL,
        implementation_id: "in-process-leaderless-quorum-diagnostic-v1",
        enabled: true,
        supported_read_consistency_modes: &[
            crate::vocab::READ_CONSISTENCY_LINEARIZABLE,
            crate::vocab::READ_CONSISTENCY_LOCAL_STALE,
        ],
        capabilities: &[
            super::ENGINE_CAPABILITY_LINEARIZABLE_READ,
            super::ENGINE_CAPABILITY_LOCAL_STALE_READ,
        ],
        currentness_evidence_classes: &["leaderless-quorum-certificate"],
        membership_capabilities: &[super::MEMBERSHIP_CAPABILITY_DENY_UNSUPPORTED],
        production_admission_status: crate::roster::PRODUCTION_STATUS_EXPERIMENTAL,
        required_evidence_refs: Vec::new(),
        conformance_receipt_refs: Vec::new(),
        caveats: crate::roster::tuning::default_consensus_caveats(),
    })
}

fn disabled_fixture_engine_descriptor() -> crate::roster::denial::Result<super::types::ConsensusEngineDescriptor> {
    descriptor(&ConsensusEngineDescriptorInput {
        profile_id: "disabled-fixture-engine",
        profile_version: "disabled-fixture-v1",
        implementation_id: "disabled-fixture-implementation-v1",
        enabled: false,
        supported_read_consistency_modes: &[crate::vocab::READ_CONSISTENCY_LINEARIZABLE],
        capabilities: &[super::ENGINE_CAPABILITY_PROPOSAL],
        currentness_evidence_classes: &["fixture-currentness"],
        membership_capabilities: &[super::MEMBERSHIP_CAPABILITY_DENY_UNSUPPORTED],
        production_admission_status: super::ENGINE_STATUS_DISABLED,
        required_evidence_refs: vec![crate::roster::synthetic_ref("disabled-evidence")],
        conformance_receipt_refs: vec![crate::roster::synthetic_ref("disabled-conformance")],
        caveats: vec!["disabled fixture only".to_owned()],
    })
}

pub(super) fn descriptor(
    input: &ConsensusEngineDescriptorInput<'_>,
) -> crate::roster::denial::Result<super::types::ConsensusEngineDescriptor> {
    parse_consensus_engine_descriptor(&consensus_engine_descriptor_value(input)?)
}

fn consensus_engine_descriptor_value(
    input: &ConsensusEngineDescriptorInput<'_>,
) -> crate::roster::denial::Result<molten_preserves_core::model::PackedValue> {
    crate::roster::screening::validate_non_empty(input.profile_id, "consensus engine profile")?;
    crate::roster::screening::validate_non_empty(input.profile_version, "consensus engine profile version")?;
    crate::roster::screening::validate_non_empty(input.implementation_id, "consensus engine implementation id")?;
    crate::roster::screening::validate_refs(&input.required_evidence_refs, "consensus engine evidence ref")?;
    crate::roster::screening::validate_refs(&input.conformance_receipt_refs, "consensus engine conformance ref")?;
    crate::roster::screening::validate_caveats(&input.caveats)?;
    Ok(molten_preserves_core::build::record("consensus-engine-descriptor-v1", vec![
        molten_preserves_core::build::string(super::CONSENSUS_ENGINE_DESCRIPTOR_SCHEMA),
        molten_preserves_core::build::record("profile", vec![molten_preserves_core::build::string(input.profile_id)]),
        molten_preserves_core::build::record("version", vec![molten_preserves_core::build::string(
            input.profile_version,
        )]),
        molten_preserves_core::build::record("implementation", vec![molten_preserves_core::build::string(
            input.implementation_id,
        )]),
        molten_preserves_core::build::record("enabled", vec![molten_preserves_core::build::bool_value(
            molten_preserves_core::build::BooleanAtom::from(input.enabled),
        )]),
        molten_preserves_core::build::record("read-consistency", vec![molten_preserves_core::build::refs_sequence(
            input.supported_read_consistency_modes,
        )]),
        molten_preserves_core::build::record("capabilities", vec![molten_preserves_core::build::refs_sequence(
            input.capabilities,
        )]),
        molten_preserves_core::build::record("currentness", vec![molten_preserves_core::build::refs_sequence(
            input.currentness_evidence_classes,
        )]),
        molten_preserves_core::build::record("membership", vec![molten_preserves_core::build::refs_sequence(
            input.membership_capabilities,
        )]),
        molten_preserves_core::build::record("production-status", vec![molten_preserves_core::build::string(
            input.production_admission_status,
        )]),
        molten_preserves_core::build::record("evidence", vec![molten_preserves_core::build::refs_sequence(
            &input.required_evidence_refs,
        )]),
        molten_preserves_core::build::record("conformance", vec![molten_preserves_core::build::refs_sequence(
            &input.conformance_receipt_refs,
        )]),
        molten_preserves_core::build::record("caveats", vec![molten_preserves_core::build::refs_sequence(
            &input.caveats,
        )]),
    ]))
}

pub fn parse_consensus_engine_descriptor(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::types::ConsensusEngineDescriptor> {
    let fields = crate::roster::columns::record_fields_or(
        value,
        "consensus-engine-descriptor-v1",
        super::CONSENSUS_ENGINE_DESCRIPTOR_FIELD_COUNT,
        "expected <consensus-engine-descriptor-v1 ...>",
    )?;
    crate::roster::columns::require_schema(
        &fields[0],
        super::CONSENSUS_ENGINE_DESCRIPTOR_SCHEMA,
        "consensus engine descriptor schema",
    )?;
    let profile_id = crate::roster::columns::record_string(&fields[1], "profile")?;
    let profile_version = crate::roster::columns::record_string(&fields[2], "version")?;
    let implementation_id = crate::roster::columns::record_string(&fields[3], "implementation")?;
    let is_enabled = crate::roster::columns::record_bool(&fields[4], "enabled")?;
    let supported_read_consistency_modes =
        crate::roster::columns::parse_string_sequence(&fields[5], "read-consistency")?;
    crate::roster::screening::validate_read_consistency_support(&supported_read_consistency_modes)?;
    let descriptor = super::types::ConsensusEngineDescriptor {
        descriptor_ref: molten_preserves_core::build::canonical_hash(value),
        profile_id,
        profile_version,
        implementation_id,
        enabled: is_enabled,
        supported_read_consistency_modes,
        capabilities: crate::roster::columns::parse_string_sequence(&fields[6], "capabilities")?,
        currentness_evidence_classes: crate::roster::columns::parse_string_sequence(&fields[7], "currentness")?,
        membership_capabilities: crate::roster::columns::parse_string_sequence(&fields[8], "membership")?,
        production_admission_status: crate::roster::columns::record_string(&fields[9], "production-status")?,
        required_evidence_refs: crate::roster::columns::parse_ref_sequence(&fields[10], "evidence")?,
        conformance_receipt_refs: crate::roster::columns::parse_ref_sequence(&fields[11], "conformance")?,
        caveats: crate::roster::columns::parse_string_sequence(&fields[12], "caveats")?,
        value: value.clone(),
    };
    validate_engine_descriptor_kernel(&descriptor)?;
    Ok(descriptor)
}

fn validate_engine_descriptor_kernel(
    descriptor: &super::types::ConsensusEngineDescriptor,
) -> crate::roster::denial::Result<()> {
    crate::roster::screening::validate_non_empty(&descriptor.profile_id, "consensus engine profile")?;
    crate::roster::screening::validate_non_empty(&descriptor.profile_version, "consensus engine profile version")?;
    crate::roster::screening::validate_non_empty(&descriptor.implementation_id, "consensus engine implementation id")?;
    crate::roster::screening::validate_string_items(&descriptor.capabilities, "consensus engine capability")?;
    crate::roster::screening::validate_string_items(
        &descriptor.currentness_evidence_classes,
        "consensus engine currentness class",
    )?;
    crate::roster::screening::validate_string_items(
        &descriptor.membership_capabilities,
        "consensus engine membership capability",
    )?;
    crate::roster::screening::validate_caveats(&descriptor.caveats)
}

fn consensus_engine_registry_value(
    entries: &[super::types::ConsensusEngineDescriptor],
) -> crate::roster::denial::Result<molten_preserves_core::model::PackedValue> {
    crate::roster::screening::ensure_count_at_most(
        entries.len(),
        crate::roster::MAX_RAFT_REFS,
        "consensus engine registry entries",
    )?;
    if entries.is_empty() {
        return Err(crate::roster::denial::RegistryError::Denied("consensus engine registry requires entries"));
    }
    Ok(molten_preserves_core::build::record("consensus-engine-registry-v1", vec![
        molten_preserves_core::build::string(super::CONSENSUS_ENGINE_REGISTRY_SCHEMA),
        molten_preserves_core::build::record("entries", vec![molten_preserves_core::build::sequence(
            entries.iter().map(|entry| entry.value.clone()).collect(),
        )]),
        molten_preserves_core::build::checks_value(&[
            ("explicit-engine-registry", super::ENGINE_DECISION_PASS),
            ("fail-closed-resolution", super::ENGINE_DECISION_PASS),
        ]),
    ]))
}

pub fn parse_consensus_engine_registry(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::types::ConsensusEngineRegistry> {
    let fields = crate::roster::columns::record_fields_or(
        value,
        "consensus-engine-registry-v1",
        super::CONSENSUS_ENGINE_REGISTRY_FIELD_COUNT,
        "expected <consensus-engine-registry-v1 ...>",
    )?;
    crate::roster::columns::require_schema(
        &fields[0],
        super::CONSENSUS_ENGINE_REGISTRY_SCHEMA,
        "consensus engine registry schema",
    )?;
    let values = crate::roster::columns::field_sequence(&fields[1], "entries")?;
    crate::roster::screening::ensure_count_at_most(
        values.len(),
        crate::roster::MAX_RAFT_REFS,
        "consensus engine registry entries",
    )?;
    let entries = values
        .iter()
        .map(parse_consensus_engine_descriptor)
        .collect::<crate::roster::denial::Result<Vec<_>>>()?;
    require_unique_engine_keys(&entries)?;
    crate::roster::columns::require_check(
        &crate::roster::columns::parse_checks(&fields[2])?,
        "explicit-engine-registry",
        "consensus engine registry",
    )?;
    Ok(super::types::ConsensusEngineRegistry {
        registry_ref: molten_preserves_core::build::canonical_hash(value),
        entries,
        value: value.clone(),
    })
}

fn require_unique_engine_keys(
    entries: &[super::types::ConsensusEngineDescriptor],
) -> crate::roster::denial::Result<()> {
    let mut keys = alloc::collections::BTreeSet::new();
    for entry in entries {
        let key = format!("{}@{}", entry.profile_id, entry.profile_version);
        if !keys.insert(key.clone()) {
            return Err(crate::roster::denial::RegistryError::DuplicateEngineEntry { key });
        }
    }
    Ok(())
}
