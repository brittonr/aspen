//! Fail-closed engine admission against the registry, and resolving the registry's own engine.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[impl molten.consensus.engine_admission_policy]
// r[impl molten.testing.consensus_registry_negative_fixtures]
pub fn admit_consensus_engine(
    registry: &super::types::ConsensusEngineRegistry,
    input: &super::types::ConsensusEngineAdmissionInput,
) -> crate::roster::denial::Result<super::types::ConsensusEngineAdmissionReceipt> {
    let descriptor = registry
        .entries
        .iter()
        .find(|entry| entry.profile_id == input.algorithm_profile && entry.profile_version == input.profile_version);
    let diagnostics = match descriptor {
        Some(descriptor) => engine_admission_diagnostics(descriptor, input)?,
        None => vec![unresolved_engine_diagnostic(registry, input)],
    };
    crate::roster::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: diagnostics.len(),
            maximum: crate::roster::MAX_RAFT_DIAGNOSTICS,
        },
        "consensus engine admission diagnostics",
    )?;
    let decision = super::pass_or_deny(diagnostics.is_empty());
    debug_assert!(diagnostics.len() <= crate::roster::MAX_RAFT_DIAGNOSTICS);
    debug_assert!(!decision.is_empty());
    let value = consensus_engine_admission_receipt_value(input, descriptor, decision, &diagnostics)?;
    Ok(super::types::ConsensusEngineAdmissionReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        descriptor: descriptor.cloned(),
        diagnostics,
        value,
    })
}

fn unresolved_engine_diagnostic(
    registry: &super::types::ConsensusEngineRegistry,
    input: &super::types::ConsensusEngineAdmissionInput,
) -> String {
    let (profile, version) = (&input.algorithm_profile, &input.profile_version);
    if registry.entries.iter().any(|entry| entry.profile_id == *profile) {
        return format!("consensus engine profile version mismatch for {profile} version {version}");
    }
    format!("unsupported consensus engine profile {profile} version {version}")
}

fn engine_admission_diagnostics(
    descriptor: &super::types::ConsensusEngineDescriptor,
    input: &super::types::ConsensusEngineAdmissionInput,
) -> crate::roster::denial::Result<Vec<String>> {
    let profile = &descriptor.profile_id;
    let mut diagnostics = Vec::new();
    if !descriptor.enabled {
        diagnostics.push(format!("consensus engine {profile} is disabled"));
    }
    // r[impl molten.consensus.algorithm_profile_manifest]
    // r[impl molten.fabric_consistency.production_admission]
    if input.requested_environment == super::CONSENSUS_ENVIRONMENT_PRODUCTION
        && descriptor.production_admission_status != crate::roster::PRODUCTION_STATUS_ADMITTED
    {
        diagnostics.push(format!(
            "consensus engine {profile} is not admitted for production runtime; status {}",
            descriptor.production_admission_status
        ));
    }
    if descriptor.required_evidence_refs.is_empty() {
        diagnostics.push(format!("consensus engine {profile} missing proof/model evidence"));
    }
    if descriptor.conformance_receipt_refs.is_empty() {
        diagnostics.push(format!("consensus engine {profile} missing conformance refs"));
    }
    if !descriptor.supported_read_consistency_modes.contains(&input.requested_read_consistency) {
        diagnostics.push(format!(
            "unsupported read consistency mode {} for consensus engine {profile}",
            input.requested_read_consistency
        ));
    }
    diagnostics.extend(
        input
            .required_capabilities
            .iter()
            .filter(|capability| !descriptor.capabilities.contains(capability))
            .map(|capability| format!("unsupported consensus engine capability {capability} for {profile}")),
    );
    crate::roster::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: input.required_capabilities.len(),
            maximum: crate::roster::MAX_RAFT_REFS,
        },
        "consensus engine required capabilities",
    )?;
    debug_assert!(input.required_capabilities.len() <= crate::roster::MAX_RAFT_REFS);
    debug_assert!(diagnostics.len() >= usize::from(!descriptor.enabled));
    Ok(diagnostics)
}

fn consensus_engine_admission_receipt_value(
    input: &super::types::ConsensusEngineAdmissionInput,
    descriptor: Option<&super::types::ConsensusEngineDescriptor>,
    decision: &str,
    diagnostics: &[String],
) -> crate::roster::denial::Result<molten_preserves_core::model::PackedValue> {
    crate::roster::screening::validate_read_consistency_mode(&input.requested_read_consistency)?;
    crate::roster::screening::validate_string_items(
        &input.required_capabilities,
        "consensus engine required capability",
    )?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!input.requested_read_consistency.is_empty());
    let evidence = descriptor.map_or(&[][..], |entry| entry.required_evidence_refs.as_slice());
    let has_conformance = descriptor.is_some_and(|entry| !entry.conformance_receipt_refs.is_empty());
    Ok(molten_preserves_core::build::record("consensus-engine-admission-receipt-v1", vec![
        molten_preserves_core::build::string(super::CONSENSUS_ENGINE_ADMISSION_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("profile", vec![molten_preserves_core::build::string(
            &input.algorithm_profile,
        )]),
        molten_preserves_core::build::record("version", vec![molten_preserves_core::build::string(
            &input.profile_version,
        )]),
        molten_preserves_core::build::record("environment", vec![molten_preserves_core::build::string(
            &input.requested_environment,
        )]),
        molten_preserves_core::build::record("read-consistency", vec![molten_preserves_core::build::string(
            &input.requested_read_consistency,
        )]),
        molten_preserves_core::build::record("capabilities", vec![molten_preserves_core::build::refs_sequence(
            &input.required_capabilities,
        )]),
        molten_preserves_core::build::record("descriptor", vec![molten_preserves_core::build::optional_ref_value(
            descriptor.map(|entry| entry.descriptor_ref.as_str()),
        )]),
        molten_preserves_core::build::record("implementation", vec![molten_preserves_core::build::string(
            descriptor.map_or("none", |entry| entry.implementation_id.as_str()),
        )]),
        molten_preserves_core::build::record("evidence", vec![molten_preserves_core::build::refs_sequence(evidence)]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("engine-registry-resolved", decision),
            ("production-admission-policy", decision),
            ("conformance-evidence-bound", super::pass_or_deny(has_conformance)),
        ]),
    ]))
}

const ENGINE_ADMISSION_RECEIPT_SPEC: crate::roster::columns::ReceiptEnvelopeSpec =
    crate::roster::columns::ReceiptEnvelopeSpec {
        label: "consensus-engine-admission-receipt-v1",
        arity: super::CONSENSUS_ENGINE_ADMISSION_FIELD_COUNT,
        shape_error: "expected <consensus-engine-admission-receipt-v1 ...>",
        schema: super::CONSENSUS_ENGINE_ADMISSION_RECEIPT_SCHEMA,
        schema_field: "consensus engine admission schema",
        checks_index: 11,
        required_check: "engine-registry-resolved",
        check_context: "consensus engine admission",
        diagnostics_index: 10,
    };

pub fn parse_consensus_engine_admission_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::types::ConsensusEngineAdmissionReceipt> {
    let parsed = crate::roster::columns::parse_receipt_envelope(value, &ENGINE_ADMISSION_RECEIPT_SPEC, |_| Ok(()))?;
    Ok(super::types::ConsensusEngineAdmissionReceipt {
        receipt_ref: parsed.receipt_ref,
        decision: parsed.decision,
        descriptor: None,
        diagnostics: parsed.diagnostics,
        value: parsed.value,
    })
}

pub fn resolve_control_registry_engine(
    manifest: &crate::roster::types::RaftGroupManifest,
) -> crate::roster::denial::Result<super::types::ConsensusEngineAdmissionReceipt> {
    resolve_control_registry_engine_for_environment(manifest, super::CONSENSUS_ENVIRONMENT_PRODUCTION)
}

pub fn resolve_control_registry_model_engine(
    manifest: &crate::roster::types::RaftGroupManifest,
) -> crate::roster::denial::Result<super::types::ConsensusEngineAdmissionReceipt> {
    resolve_control_registry_engine_for_environment(manifest, super::CONSENSUS_ENVIRONMENT_MODEL)
}

fn resolve_control_registry_engine_for_environment(
    manifest: &crate::roster::types::RaftGroupManifest,
    requested_environment: &str,
) -> crate::roster::denial::Result<super::types::ConsensusEngineAdmissionReceipt> {
    let registry = super::catalog::default_consensus_engine_registry()?;
    admit_consensus_engine(&registry, &super::types::ConsensusEngineAdmissionInput {
        algorithm_profile: manifest.algorithm_profile.clone(),
        profile_version: manifest.admitted_profile_version.clone(),
        requested_environment: requested_environment.to_owned(),
        requested_read_consistency: crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED.to_owned(),
        required_capabilities: [
            super::ENGINE_CAPABILITY_PROPOSAL,
            super::ENGINE_CAPABILITY_LOCAL_COMMITTED_READ,
            super::ENGINE_CAPABILITY_SNAPSHOT,
            super::ENGINE_CAPABILITY_RECOVERY,
        ]
        .map(str::to_owned)
        .to_vec(),
    })
}

pub fn consensus_engine_readback_summary(descriptor: &super::types::ConsensusEngineDescriptor) -> String {
    format!(
        "consensus-engine profile={} version={} implementation={} enabled={} production={} capabilities={} currentness={} conformance={} caveats={}",
        descriptor.profile_id,
        descriptor.profile_version,
        descriptor.implementation_id,
        descriptor.enabled,
        descriptor.production_admission_status,
        descriptor.capabilities.join(","),
        descriptor.currentness_evidence_classes.join(","),
        descriptor.conformance_receipt_refs.len(),
        descriptor.caveats.join(",")
    )
}
