//! Native per-family capability-qualification verifiers mapped explicitly to every `nixos-vm`
//! and `cross-host` family in `config/capability-report/capabilities.json`.
//!
//! Enforces row-matched execution environment, exact `binding_ref` equality, independent physical
//! placement readback for `*-cross-host`, strict exclusion of dev-only `patchbay`/`loopback` and
//! bare-metal-for-VM evidence, cross-family isolation (rejecting a valid Raft bundle for unrelated
//! rows), and `not-recorded` for unexecuted rows.

use std::collections::BTreeMap;

use super::bundle::DynamicReader;
use super::bundle::verify_dynamic_evidence_bundle;
use super::classes::FAMILY_EVIDENCE_SCHEMA;
use super::classes::is_rejected_simulated_backend;
use super::declaration::DynamicEnvironmentDeclaration;
use super::declaration::ExecutionRail;
pub use super::family_model::*;
use super::issue::DynamicIssue;
use super::placement::is_loopback_endpoint;
use super::placement::verify_physical_placement;
use crate::capability_qualification::Environment;

/// Validates a per-family native capability evidence artifact for `target_family` against
/// `declaration` and `expected_binding_ref`, enforcing row-matched environment, placement readback,
/// declaration key authentication, and strict cross-family isolation.
// r[impl molten.capability_qualification.native_cross_host_producers]
pub fn verify_family_evidence(
    target_family: CapabilityFamilyId,
    artifact: &FamilyEvidenceArtifact,
    declaration: &DynamicEnvironmentDeclaration,
    expected_binding_ref: &str,
    read: &mut DynamicReader<'_>,
) -> Result<VerifiedFamilyRow, DynamicIssue> {
    let h = &artifact.header;
    if h.schema != FAMILY_EVIDENCE_SCHEMA {
        return Err(DynamicIssue::Schema);
    }
    if h.provenance_mode == "cassette-replay" {
        return Err(DynamicIssue::CassetteReplayDenied);
    }
    if h.provenance_mode != "fresh-execution" {
        return Err(DynamicIssue::SummaryMode);
    }
    if h.evidence_kind != target_family.expected_evidence_kind() || artifact.payload.kind() != h.evidence_kind {
        return Err(DynamicIssue::CrossFamilySubstitutionDenied);
    }
    if h.family_id != target_family.as_str() || h.capability_id != target_family.capability_id() {
        return Err(DynamicIssue::CrossFamilySubstitutionDenied);
    }
    if !crate::live_reliability::profile::is_ref(expected_binding_ref)
        || h.binding_ref != expected_binding_ref
        || !crate::live_reliability::profile::is_ref(&h.selection_ref)
    {
        return Err(DynamicIssue::BindingRef);
    }
    if h.declaration_ref != declaration.declaration_ref {
        return Err(DynamicIssue::DeclarationRef);
    }
    check_family_environment_and_rail(target_family, h, declaration)?;
    crate::live_reliability::authority::verify_invocation(
        &declaration.topology.controller_client_public_key,
        h,
        &artifact.controller_signature,
    )
    .map_err(|_| DynamicIssue::ControllerSignature)?;

    if target_family.environment() == Environment::CrossHost {
        let readback = artifact.placement_readback.as_ref().ok_or(DynamicIssue::PlacementReadbackMissing)?;
        verify_physical_placement(declaration, readback)?;
    }

    judge_family_payload(artifact, declaration, expected_binding_ref, read)?;

    let evidence_ref = crate::live_reliability::profile::canonical_ref(artifact).map_err(|_| DynamicIssue::Encoding)?;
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
    declaration: &DynamicEnvironmentDeclaration,
    expected_binding_ref: &str,
    read: &mut DynamicReader<'_>,
) -> Result<VerifiedFamilyRow, DynamicIssue> {
    if let Some(schema) = document.get("schema").and_then(serde_json::Value::as_str)
        && (schema == super::classes::DYNAMIC_BUNDLE_SCHEMA
            || schema == crate::live_reliability::campaign::bundle::SCHEMA)
        && target_family.expected_evidence_kind() != FamilyEvidenceKind::ControlPlaneRaftDynamic
    {
        return Err(DynamicIssue::CrossFamilySubstitutionDenied);
    }
    let artifact: FamilyEvidenceArtifact =
        serde_json::from_value(document.clone()).map_err(|_| DynamicIssue::Schema)?;
    verify_family_evidence(target_family, &artifact, declaration, expected_binding_ref, read)
}

/// Evaluates every requested family row, leaving unexecuted rows strictly `NotRecorded`
/// (`"not-recorded"`) and denying invalid rows fail-closed without populating any row.
// r[impl molten.capability_qualification.native_cross_host_producers]
pub fn evaluate_capability_rows(
    families: &[CapabilityFamilyId],
    supplied: &BTreeMap<CapabilityFamilyId, FamilyEvidenceArtifact>,
    declaration: &DynamicEnvironmentDeclaration,
    expected_binding_ref: &str,
    read: &mut DynamicReader<'_>,
) -> BTreeMap<CapabilityFamilyId, FamilyRowStatus> {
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
    declaration: &DynamicEnvironmentDeclaration,
) -> Result<(), DynamicIssue> {
    if header.network_backend == "loopback" {
        return Err(DynamicIssue::LoopbackPathDenied);
    }
    if is_rejected_simulated_backend(&header.network_backend) {
        return Err(DynamicIssue::SimulatedBackendDenied);
    }
    if header.execution_rail == "bare-metal" && target_family.environment() == Environment::NixosVm {
        return Err(DynamicIssue::BareMetalForVmDenied);
    }
    if target_family.environment() == Environment::CrossHost
        && (declaration.execution_rail == ExecutionRail::HermeticNixosVm
            || header.execution_rail == ExecutionRail::HermeticNixosVm.as_str()
            || !declaration.capability_scope.cross_host_admissible)
    {
        return Err(DynamicIssue::VmForCrossHostDenied);
    }
    if header.environment != target_family.environment()
        || declaration.execution_rail != target_family.expected_rail()
        || header.execution_rail != target_family.expected_rail().as_str()
    {
        return Err(DynamicIssue::FamilyEnvironmentMismatch);
    }
    let is_allowed = declaration.capability_scope.allowed_families.iter().any(|f| f == target_family.as_str());
    let is_forbidden = declaration.capability_scope.forbidden_families.iter().any(|f| f == target_family.as_str());
    if !is_allowed || is_forbidden {
        return Err(DynamicIssue::FamilyEnvironmentMismatch);
    }
    Ok(())
}

fn judge_family_payload(
    artifact: &FamilyEvidenceArtifact,
    declaration: &DynamicEnvironmentDeclaration,
    expected_binding_ref: &str,
    read: &mut DynamicReader<'_>,
) -> Result<(), DynamicIssue> {
    match &artifact.payload {
        FamilyEvidencePayload::DurableRestart {
            pre_restart_store_ref,
            post_restart_store_ref,
            committed_records_verified,
            independent_readback_host,
        } => {
            if !crate::live_reliability::profile::is_ref(pre_restart_store_ref)
                || !crate::live_reliability::profile::is_ref(post_restart_store_ref)
                || pre_restart_store_ref != post_restart_store_ref
                || *committed_records_verified == 0
                || independent_readback_host.trim().is_empty()
            {
                return Err(DynamicIssue::ContentMalformed);
            }
            Ok(())
        }
        FamilyEvidencePayload::PostEffectUncertainty {
            external_observer_host,
            effect_observed_ref,
            classified_uncertain,
            silent_replays,
        } => {
            if external_observer_host.trim().is_empty()
                || !crate::live_reliability::profile::is_ref(effect_observed_ref)
                || !*classified_uncertain
                || *silent_replays != 0
            {
                return Err(DynamicIssue::ContentMalformed);
            }
            Ok(())
        }
        FamilyEvidencePayload::TransportFrameAndFencing {
            sender_endpoint,
            receiver_endpoint,
            transport_path,
            authenticated_frames_verified,
            wrong_peer_denied,
            stale_generation_denied,
            clean_teardown_verified,
        } => {
            if is_loopback_endpoint(sender_endpoint)
                || is_loopback_endpoint(receiver_endpoint)
                || transport_path == "loopback"
            {
                return Err(DynamicIssue::LoopbackPathDenied);
            }
            if is_rejected_simulated_backend(transport_path) {
                return Err(DynamicIssue::SimulatedBackendDenied);
            }
            if sender_endpoint == receiver_endpoint
                || *authenticated_frames_verified == 0
                || !*wrong_peer_denied
                || !*stale_generation_denied
                || !*clean_teardown_verified
            {
                return Err(DynamicIssue::ContentMalformed);
            }
            Ok(())
        }
        FamilyEvidencePayload::WorldRestoreCurrentAdmission {
            pre_restart_admission_ref,
            restored_admission_ref,
            stale_admission_denied,
            deterministic_continuation_verified,
        } => {
            if !crate::live_reliability::profile::is_ref(pre_restart_admission_ref)
                || pre_restart_admission_ref != restored_admission_ref
                || !*stale_admission_denied
                || !*deterministic_continuation_verified
            {
                return Err(DynamicIssue::ContentMalformed);
            }
            Ok(())
        }
        FamilyEvidencePayload::ControlPlaneRaftDynamic { dynamic_bundle } => {
            if dynamic_bundle.binding_ref != expected_binding_ref {
                return Err(DynamicIssue::BindingRef);
            }
            verify_dynamic_evidence_bundle(dynamic_bundle, declaration, read)?;
            Ok(())
        }
    }
}
