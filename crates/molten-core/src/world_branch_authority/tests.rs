use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const POLICY_GENERATION: u64 = 1;
const TRANSFER_GENERATION: u64 = 2;
const SOURCE_LIMIT: u64 = 100;
const DESTINATION_LIMIT: u64 = 50;

mod promotion;

fn content_ref(label: &str) -> String {
    let mut hasher = blake3::Hasher::new_derive_key("onixresearch.molten.world-branch-authority.test.v1");
    hasher.update(label.as_bytes());
    format!("blake3:{}", hasher.finalize().to_hex())
}

fn scope(resource: &str, abilities: &[&str], limit: Option<u64>) -> NormalizedCapabilityScope {
    NormalizedCapabilityScope::new(resource, abilities.iter().map(|ability| (*ability).to_string()), limit)
        .expect("valid normalized test scope")
}

fn facts(kind: CapabilityKind, action: LineageAction) -> LineageGovFacts {
    let source_scope = scope("service/root", &["read", "write"], Some(SOURCE_LIMIT));
    let destination_scope = if kind == CapabilityKind::ScopedService {
        scope("service/root/child", &["read"], Some(DESTINATION_LIMIT))
    } else {
        source_scope.clone()
    };
    LineageGovFacts {
        capability_kind: kind,
        action,
        source_branch_ref: content_ref("source-branch"),
        destination_branch_ref: content_ref("destination-branch"),
        capability_ref: content_ref("capability"),
        source_scope,
        destination_scope,
        policy_generation: POLICY_GENERATION,
        mapping_lossless: true,
    }
}

fn current() -> CurrentGovernanceFacts {
    CurrentGovernanceFacts {
        observation_ref: content_ref("current-authority"),
        policy_current: true,
        capability_current: true,
        revocation_current: true,
        replay_current: true,
        scope_current: true,
        ucan_verified: true,
    }
}

fn plan(kind: CapabilityKind, action: LineageAction) -> LineageGovPlan {
    plan_lineage_gov(
        basalt::world_branch_authority::DEFAULT_WORLD_BRANCH_AUTHORITY_POLICY_JSON,
        &facts(kind, action),
        &current(),
    )
}

fn observation(plan: &LineageGovPlan) -> LineageRealizationObservation {
    let promotion_admission = (plan.mode == Some(LineageMode::PromotionGated)).then(|| promotion::admission(plan));
    let mut evidence_refs = plan
        .obligations
        .iter()
        .enumerate()
        .filter(|(_, obligation)| **obligation != LineageObligation::DenyActivation)
        .map(|(index, _)| content_ref(&format!("evidence-{index}")))
        .collect::<Vec<_>>();
    if let Some(admission) = &promotion_admission {
        evidence_refs = vec![
            admission.promotion_plan_ref.clone(),
            admission.reservation_ref.clone(),
            admission.admission_ref.clone(),
        ];
    }
    debug_assert_eq!(promotion_admission.is_some(), plan.mode == Some(LineageMode::PromotionGated));
    debug_assert!(!plan.plan_ref.is_empty());
    LineageRealizationObservation {
        plan_ref: plan.plan_ref.clone(),
        policy_ref: plan.policy_ref.clone(),
        capability_ref: plan.capability_ref.clone(),
        operation_ref: promotion_admission
            .as_ref()
            .map_or_else(|| content_ref("operation"), |admission| admission.admission_ref.clone()),
        evidence_refs,
        destination_scope: plan.destination_scope.clone(),
        destination_grant_current: true,
        source_active: plan.mode != Some(LineageMode::Linear),
        destination_active: false,
        transfer_generation: (plan.mode == Some(LineageMode::Linear)).then_some(TRANSFER_GENERATION),
        simulation_adapter_ref: (plan.mode == Some(LineageMode::SimulationOnly))
            .then(|| content_ref("simulation-adapter")),
        simulation_adapter_deterministic: plan.mode == Some(LineageMode::SimulationOnly),
        release_reservation_ref: promotion_admission.as_ref().map(|admission| admission.reservation_ref.clone()),
        promotion_admission,
        bearer_material_present: false,
        receipt_claims_authority: false,
    }
}

// r[verify molten.world_branch_authority.verification]
#[test]
fn maps_every_closed_basalt_mode_without_minting_governance() {
    let cases = [
        (CapabilityKind::PublicArtifact, LineageAction::Create, LineageMode::Copyable),
        (CapabilityKind::ScopedService, LineageAction::Create, LineageMode::Attenuated),
        (CapabilityKind::ExclusiveLease, LineageAction::Transfer, LineageMode::Linear),
        (CapabilityKind::ExternalEffect, LineageAction::Simulate, LineageMode::SimulationOnly),
        (CapabilityKind::DeferredEffect, LineageAction::Promote, LineageMode::PromotionGated),
        (CapabilityKind::HostSecret, LineageAction::Activate, LineageMode::ReplaceBeforeActivation),
    ];
    for (kind, action, expected_mode) in cases {
        let plan = plan(kind, action);
        assert!(plan.allowed);
        assert_eq!(plan.mode, Some(expected_mode));
        assert!(!plan.obligations.is_empty());
        assert_eq!(plan.non_claims.len(), WORLD_BRANCH_AUTHORITY_NON_CLAIMS.len());
    }
    let denied = plan(CapabilityKind::BearerCredential, LineageAction::Create);
    assert!(!denied.allowed);
    assert_eq!(denied.mode, Some(LineageMode::NonBranchable));
    assert_eq!(denied.diagnostic, LineageGovDiagnostic::ActionModeMismatch);
}

#[test]
fn mapping_widening_attenuation_and_currentness_fail_closed() {
    let mut lossy = facts(CapabilityKind::PublicArtifact, LineageAction::Create);
    lossy.mapping_lossless = false;
    let denied = plan_lineage_gov(
        basalt::world_branch_authority::DEFAULT_WORLD_BRANCH_AUTHORITY_POLICY_JSON,
        &lossy,
        &current(),
    );
    assert_eq!(denied.diagnostic, LineageGovDiagnostic::MappingLossy);

    let mut widened = facts(CapabilityKind::ScopedService, LineageAction::Create);
    widened.destination_scope = scope("service", &["read", "write"], None);
    let denied = plan_lineage_gov(
        basalt::world_branch_authority::DEFAULT_WORLD_BRANCH_AUTHORITY_POLICY_JSON,
        &widened,
        &current(),
    );
    assert_eq!(denied.diagnostic, LineageGovDiagnostic::ScopeWidened);

    let mut not_narrower = facts(CapabilityKind::ScopedService, LineageAction::Create);
    not_narrower.destination_scope = not_narrower.source_scope.clone();
    let denied = plan_lineage_gov(
        basalt::world_branch_authority::DEFAULT_WORLD_BRANCH_AUTHORITY_POLICY_JSON,
        &not_narrower,
        &current(),
    );
    assert_eq!(denied.diagnostic, LineageGovDiagnostic::AttenuationNotNarrower);

    let mut stale = current();
    stale.revocation_current = false;
    let denied = plan_lineage_gov(
        basalt::world_branch_authority::DEFAULT_WORLD_BRANCH_AUTHORITY_POLICY_JSON,
        &facts(CapabilityKind::PublicArtifact, LineageAction::Create),
        &stale,
    );
    assert_eq!(denied.diagnostic, LineageGovDiagnostic::CurrentnessDenied);

    let malformed_policy = basalt::world_branch_authority::DEFAULT_WORLD_BRANCH_AUTHORITY_POLICY_JSON
        .replace("\"copyable\"", "\"future-copy\"");
    let denied =
        plan_lineage_gov(&malformed_policy, &facts(CapabilityKind::PublicArtifact, LineageAction::Create), &current());
    assert_eq!(denied.diagnostic, LineageGovDiagnostic::PolicyMalformed);

    let mut missing_ucan = current();
    missing_ucan.ucan_verified = false;
    let denied = plan_lineage_gov(
        basalt::world_branch_authority::DEFAULT_WORLD_BRANCH_AUTHORITY_POLICY_JSON,
        &facts(CapabilityKind::PublicArtifact, LineageAction::Create),
        &missing_ucan,
    );
    assert_eq!(denied.diagnostic, LineageGovDiagnostic::UcanCompositionMissing);

    let mut replayed = current();
    replayed.replay_current = false;
    let denied = plan_lineage_gov(
        basalt::world_branch_authority::DEFAULT_WORLD_BRANCH_AUTHORITY_POLICY_JSON,
        &facts(CapabilityKind::PublicArtifact, LineageAction::Create),
        &replayed,
    );
    assert_eq!(denied.diagnostic, LineageGovDiagnostic::CurrentnessDenied);

    let denied = plan_lineage_gov(
        basalt::world_branch_authority::DEFAULT_WORLD_BRANCH_AUTHORITY_POLICY_JSON,
        &facts(CapabilityKind::ExclusiveLease, LineageAction::Create),
        &current(),
    );
    assert_eq!(denied.diagnostic, LineageGovDiagnostic::ActionModeMismatch);
}

#[test]
fn complete_realizations_admit_each_supported_mode() {
    let cases = [
        (CapabilityKind::PublicArtifact, LineageAction::Create),
        (CapabilityKind::ScopedService, LineageAction::Create),
        (CapabilityKind::ExclusiveLease, LineageAction::Transfer),
        (CapabilityKind::ExternalEffect, LineageAction::Simulate),
        (CapabilityKind::DeferredEffect, LineageAction::Promote),
        (CapabilityKind::HostSecret, LineageAction::Activate),
    ];
    for (kind, action) in cases {
        let plan = plan(kind, action);
        let decision = decide_lineage_enablement(&plan, &observation(&plan), &current());
        assert!(decision.allowed, "mode {:?} denied: {:?}", plan.mode, decision.diagnostic);
        assert_eq!(decision.non_claims.len(), WORLD_BRANCH_AUTHORITY_NON_CLAIMS.len());
    }
}

#[test]
fn incomplete_uncertain_and_overclaiming_realizations_deny() {
    let linear = plan(CapabilityKind::ExclusiveLease, LineageAction::Transfer);
    let mut still_active = observation(&linear);
    still_active.source_active = true;
    assert_eq!(
        decide_lineage_enablement(&linear, &still_active, &current()).diagnostic,
        LineageGovDiagnostic::LinearOwnershipAmbiguous
    );

    let simulation = plan(CapabilityKind::ExternalEffect, LineageAction::Simulate);
    let mut missing_adapter = observation(&simulation);
    missing_adapter.simulation_adapter_ref = None;
    assert_eq!(
        decide_lineage_enablement(&simulation, &missing_adapter, &current()).diagnostic,
        LineageGovDiagnostic::SimulationAdapterMissing
    );

    let mut live_fallback = observation(&simulation);
    live_fallback.simulation_adapter_deterministic = false;
    assert_eq!(
        decide_lineage_enablement(&simulation, &live_fallback, &current()).diagnostic,
        LineageGovDiagnostic::SimulationLiveFallback
    );

    let copyable = plan(CapabilityKind::PublicArtifact, LineageAction::Create);
    let mut stale_policy = current();
    stale_policy.policy_current = false;
    assert_eq!(
        decide_lineage_enablement(&copyable, &observation(&copyable), &stale_policy).diagnostic,
        LineageGovDiagnostic::PolicyStale
    );

    let mut missing_evidence = observation(&copyable);
    missing_evidence.evidence_refs.clear();
    assert_eq!(
        decide_lineage_enablement(&copyable, &missing_evidence, &current()).diagnostic,
        LineageGovDiagnostic::MissingObligationEvidence
    );

    let mut already_active = observation(&copyable);
    already_active.destination_active = true;
    assert_eq!(
        decide_lineage_enablement(&copyable, &already_active, &current()).diagnostic,
        LineageGovDiagnostic::ObservationMismatch
    );

    let mut bearer = observation(&copyable);
    bearer.bearer_material_present = true;
    assert_eq!(
        decide_lineage_enablement(&copyable, &bearer, &current()).diagnostic,
        LineageGovDiagnostic::BearerMaterialPresent
    );

    let mut overclaim = observation(&copyable);
    overclaim.receipt_claims_authority = true;
    assert_eq!(
        decide_lineage_enablement(&copyable, &overclaim, &current()).diagnostic,
        LineageGovDiagnostic::ReceiptAuthorityOverclaim
    );
}
