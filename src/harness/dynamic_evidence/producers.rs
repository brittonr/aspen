//! Native per-family capability-qualification verifiers mapped explicitly to every `nixos-vm`
//! and `cross-host` family in `config/capability-report/capabilities.json`.
//!
//! Enforces row-matched execution environment, exact `binding_ref` equality, independent physical
//! placement readback for `*-cross-host`, strict exclusion of dev-only `patchbay`/`loopback` and
//! bare-metal-for-VM evidence, cross-family isolation (rejecting a valid Raft bundle for unrelated
//! rows), and `not-recorded` for unexecuted rows.

pub use super::family_model::*;

/// Validates a per-family native capability evidence artifact for `target_family` against
/// `declaration` and `expected_binding_ref`, enforcing row-matched environment, placement readback,
/// declaration key authentication, and strict cross-family isolation.
// r[impl molten.capability_qualification.native_cross_host_producers]
pub fn verify_family_evidence(
    target_family: CapabilityFamilyId,
    artifact: &FamilyEvidenceArtifact,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    expected_binding_ref: &str,
    read: &mut super::bundle::DynamicReader<'_>,
) -> Result<VerifiedFamilyRow, super::issue::DynamicIssue> {
    let h = &artifact.header;
    if h.schema != super::classes::FAMILY_EVIDENCE_SCHEMA {
        return Err(super::issue::DynamicIssue::Schema);
    }
    if h.provenance_mode == "cassette-replay" {
        return Err(super::issue::DynamicIssue::CassetteReplayDenied);
    }
    if h.provenance_mode != "fresh-execution" {
        return Err(super::issue::DynamicIssue::SummaryMode);
    }
    if h.evidence_kind != target_family.expected_evidence_kind() || artifact.payload.kind() != h.evidence_kind {
        return Err(super::issue::DynamicIssue::CrossFamilySubstitutionDenied);
    }
    if h.family_id != target_family.as_str() || h.capability_id != target_family.capability_id() {
        return Err(super::issue::DynamicIssue::CrossFamilySubstitutionDenied);
    }
    if !crate::live_reliability::profile::is_ref(expected_binding_ref)
        || h.binding_ref != expected_binding_ref
        || !crate::live_reliability::profile::is_ref(&h.selection_ref)
    {
        return Err(super::issue::DynamicIssue::BindingRef);
    }
    if h.declaration_ref != declaration.declaration_ref {
        return Err(super::issue::DynamicIssue::DeclarationRef);
    }
    check_family_environment_and_rail(target_family, h, declaration)?;
    crate::live_reliability::authority::verify_invocation(
        &declaration.topology.controller_client_public_key,
        h,
        &artifact.controller_signature,
    )
    .map_err(|_| super::issue::DynamicIssue::ControllerSignature)?;

    if target_family.environment() == crate::capability_qualification::Environment::CrossHost {
        let readback =
            artifact.placement_readback.as_ref().ok_or(super::issue::DynamicIssue::PlacementReadbackMissing)?;
        super::placement::verify_physical_placement(declaration, readback)?;
    }

    judge_family_payload(artifact, declaration, expected_binding_ref, read)?;

    let evidence_ref =
        crate::live_reliability::profile::canonical_ref(artifact).map_err(|_| super::issue::DynamicIssue::Encoding)?;
    debug_assert_eq!(h.family_id, target_family.as_str());
    debug_assert_eq!(h.binding_ref, expected_binding_ref);
    Ok(VerifiedFamilyRow {
        capability_id: target_family.capability_id(),
        family_id: target_family.as_str(),
        environment: target_family.environment(),
        evidence_ref,
        binding_ref: h.binding_ref.clone(),
    })
}

/// Evaluates a raw JSON artifact offered for `target_family`, explicitly denying raw Raft bundles
/// offered for any unrelated capability row with `CrossFamilySubstitutionDenied`.
pub fn verify_family_evidence_json(
    target_family: CapabilityFamilyId,
    document: &serde_json::Value,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    expected_binding_ref: &str,
    read: &mut super::bundle::DynamicReader<'_>,
) -> Result<VerifiedFamilyRow, super::issue::DynamicIssue> {
    if let Some(schema) = document.get("schema").and_then(serde_json::Value::as_str)
        && (schema == super::classes::DYNAMIC_BUNDLE_SCHEMA
            || schema == crate::live_reliability::campaign::bundle::SCHEMA)
        && target_family.expected_evidence_kind() != FamilyEvidenceKind::ControlPlaneRaftDynamic
    {
        return Err(super::issue::DynamicIssue::CrossFamilySubstitutionDenied);
    }
    let artifact: FamilyEvidenceArtifact =
        serde_json::from_value(document.clone()).map_err(|_| super::issue::DynamicIssue::Schema)?;
    verify_family_evidence(target_family, &artifact, declaration, expected_binding_ref, read)
}

/// Evaluates every requested family row, leaving unexecuted rows strictly `NotRecorded`
/// (`"not-recorded"`) and denying invalid rows fail-closed without populating any row.
// r[impl molten.capability_qualification.native_cross_host_producers]
pub fn evaluate_capability_rows(
    families: &[CapabilityFamilyId],
    supplied: &std::collections::BTreeMap<CapabilityFamilyId, FamilyEvidenceArtifact>,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    expected_binding_ref: &str,
    read: &mut super::bundle::DynamicReader<'_>,
) -> std::collections::BTreeMap<CapabilityFamilyId, FamilyRowStatus> {
    families
        .iter()
        .copied()
        .map(|family| {
            let status = match supplied.get(&family) {
                None => FamilyRowStatus::NotRecorded,
                Some(artifact) => {
                    match verify_family_evidence(family, artifact, declaration, expected_binding_ref, read) {
                        Ok(verified) => FamilyRowStatus::BoundedObserved(verified),
                        Err(issue) => FamilyRowStatus::Denied(issue),
                    }
                }
            };
            (family, status)
        })
        .collect()
}

fn check_family_environment_and_rail(
    target_family: CapabilityFamilyId,
    header: &FamilyEvidenceHeader,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
) -> Result<(), super::issue::DynamicIssue> {
    if header.network_backend == "loopback" {
        return Err(super::issue::DynamicIssue::LoopbackPathDenied);
    }
    if super::classes::is_rejected_simulated_backend(&header.network_backend) {
        return Err(super::issue::DynamicIssue::SimulatedBackendDenied);
    }
    if header.execution_rail == "bare-metal"
        && target_family.environment() == crate::capability_qualification::Environment::NixosVm
    {
        return Err(super::issue::DynamicIssue::BareMetalForVmDenied);
    }
    if target_family.environment() == crate::capability_qualification::Environment::CrossHost
        && (declaration.execution_rail == super::declaration::ExecutionRail::HermeticNixosVm
            || header.execution_rail == super::declaration::ExecutionRail::HermeticNixosVm.as_str()
            || !declaration.capability_scope.cross_host_admissible)
    {
        return Err(super::issue::DynamicIssue::VmForCrossHostDenied);
    }
    if header.environment != target_family.environment()
        || declaration.execution_rail != target_family.expected_rail()
        || header.execution_rail != target_family.expected_rail().as_str()
    {
        return Err(super::issue::DynamicIssue::FamilyEnvironmentMismatch);
    }
    let is_allowed = declaration.capability_scope.allowed_families.iter().any(|f| f == target_family.as_str());
    let is_forbidden = declaration.capability_scope.forbidden_families.iter().any(|f| f == target_family.as_str());
    if !is_allowed || is_forbidden {
        return Err(super::issue::DynamicIssue::FamilyEnvironmentMismatch);
    }
    debug_assert_eq!(header.environment, target_family.environment());
    debug_assert_eq!(declaration.execution_rail, target_family.expected_rail());
    Ok(())
}

fn judge_family_payload(
    artifact: &FamilyEvidenceArtifact,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    expected_binding_ref: &str,
    read: &mut super::bundle::DynamicReader<'_>,
) -> Result<(), super::issue::DynamicIssue> {
    match &artifact.payload {
        FamilyEvidencePayload::DurableRestart { .. } | FamilyEvidencePayload::PostEffectUncertainty { .. } => {
            judge_durability_or_uncertainty(&artifact.payload)
        }
        FamilyEvidencePayload::TransportFrameAndFencing { .. } => judge_transport_payload(&artifact.payload),
        FamilyEvidencePayload::WorldRestoreCurrentAdmission {
            pre_restart_admission_ref,
            restored_admission_ref,
            stale_admission_denied,
            deterministic_continuation_verified,
        } => {
            let has_matching_ref = crate::live_reliability::profile::is_ref(pre_restart_admission_ref)
                && pre_restart_admission_ref == restored_admission_ref;
            if !has_matching_ref || !*stale_admission_denied || !*deterministic_continuation_verified {
                return Err(super::issue::DynamicIssue::ContentMalformed);
            }
            Ok(())
        }
        FamilyEvidencePayload::ControlPlaneRaftDynamic { dynamic_bundle } => {
            if dynamic_bundle.binding_ref != expected_binding_ref {
                return Err(super::issue::DynamicIssue::BindingRef);
            }
            super::bundle::verify_dynamic_evidence_bundle(dynamic_bundle, declaration, read)?;
            Ok(())
        }
    }
}

fn judge_durability_or_uncertainty(payload: &FamilyEvidencePayload) -> Result<(), super::issue::DynamicIssue> {
    match payload {
        FamilyEvidencePayload::DurableRestart {
            pre_restart_store_ref,
            post_restart_store_ref,
            committed_records_verified,
            independent_readback_host,
        } => {
            let has_matching_refs = crate::live_reliability::profile::is_ref(pre_restart_store_ref)
                && crate::live_reliability::profile::is_ref(post_restart_store_ref)
                && pre_restart_store_ref == post_restart_store_ref;
            let has_readback = *committed_records_verified > 0 && !independent_readback_host.trim().is_empty();
            if !has_matching_refs || !has_readback {
                return Err(super::issue::DynamicIssue::ContentMalformed);
            }
            Ok(())
        }
        FamilyEvidencePayload::PostEffectUncertainty {
            external_observer_host,
            effect_observed_ref,
            classified_uncertain,
            silent_replays,
        } => {
            let has_observer_ref = !external_observer_host.trim().is_empty()
                && crate::live_reliability::profile::is_ref(effect_observed_ref);
            if !has_observer_ref || !*classified_uncertain || *silent_replays != 0 {
                return Err(super::issue::DynamicIssue::ContentMalformed);
            }
            Ok(())
        }
        FamilyEvidencePayload::TransportFrameAndFencing { .. }
        | FamilyEvidencePayload::WorldRestoreCurrentAdmission { .. }
        | FamilyEvidencePayload::ControlPlaneRaftDynamic { .. } => Err(super::issue::DynamicIssue::ContentMalformed),
    }
}

fn judge_transport_payload(payload: &FamilyEvidencePayload) -> Result<(), super::issue::DynamicIssue> {
    let FamilyEvidencePayload::TransportFrameAndFencing {
        sender_endpoint,
        receiver_endpoint,
        transport_path,
        authenticated_frames_verified,
        wrong_peer_denied,
        stale_generation_denied,
        clean_teardown_verified,
    } = payload
    else {
        return Err(super::issue::DynamicIssue::ContentMalformed);
    };
    if super::placement::is_loopback_endpoint(sender_endpoint)
        || super::placement::is_loopback_endpoint(receiver_endpoint)
        || transport_path == "loopback"
    {
        return Err(super::issue::DynamicIssue::LoopbackPathDenied);
    }
    if super::classes::is_rejected_simulated_backend(transport_path) {
        return Err(super::issue::DynamicIssue::SimulatedBackendDenied);
    }
    let has_verified_frames = sender_endpoint != receiver_endpoint && *authenticated_frames_verified > 0;
    let has_fencing_checks = *wrong_peer_denied && *stale_generation_denied && *clean_teardown_verified;
    if !has_verified_frames || !has_fencing_checks {
        return Err(super::issue::DynamicIssue::ContentMalformed);
    }
    debug_assert_ne!(sender_endpoint, receiver_endpoint);
    debug_assert!(*authenticated_frames_verified > 0);
    Ok(())
}
