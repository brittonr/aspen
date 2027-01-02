use super::model::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const ACTIVATION_IDENTITY_DOMAIN: &str = "onixresearch.molten.world-branch-authority.activation.v1";

// r[impl molten.world_branch_authority.activation]
// r[impl molten.world_branch_authority.simulation]
pub fn decide_lineage_enablement(
    plan: &LineageGovPlan,
    observation: &LineageRealizationObservation,
    current: &CurrentGovernanceFacts,
) -> LineageActivationDecision {
    let diagnostic = enablement_diagnostic(plan, observation, current);
    let is_allowed = diagnostic == LineageGovDiagnostic::Admitted;
    let decision_ref = enablement_identity(
        EnablementRefs {
            plan_ref: plan.plan_ref.as_str(),
            operation_ref: observation.operation_ref.as_str(),
            current_ref: current.observation_ref.as_str(),
        },
        is_allowed,
        diagnostic,
    );
    debug_assert!(decision_ref.starts_with("blake3:"));
    debug_assert_eq!(is_allowed, diagnostic == LineageGovDiagnostic::Admitted);
    LineageActivationDecision {
        schema: WORLD_BRANCH_AUTHORITY_ACTIVATION_SCHEMA,
        decision_ref,
        allowed: is_allowed,
        plan_ref: plan.plan_ref.clone(),
        observation_ref: observation.operation_ref.clone(),
        diagnostic,
        non_claims: WORLD_BRANCH_AUTHORITY_NON_CLAIMS.iter().map(ToString::to_string).collect(),
    }
}

fn enablement_diagnostic(
    plan: &LineageGovPlan,
    observation: &LineageRealizationObservation,
    current: &CurrentGovernanceFacts,
) -> LineageGovDiagnostic {
    if !plan.allowed || plan.mode.is_none() || plan.obligations.contains(&LineageObligation::DenyActivation) {
        return LineageGovDiagnostic::NonBranchable;
    }
    let has_invalid_ref = [
        plan.plan_ref.as_str(),
        plan.policy_ref.as_str(),
        plan.capability_ref.as_str(),
        observation.operation_ref.as_str(),
        current.observation_ref.as_str(),
    ]
    .iter()
    .any(|reference| !valid_content_ref(reference));
    if has_invalid_ref {
        return LineageGovDiagnostic::InvalidInput;
    }
    let is_observation_mismatch = [
        observation.plan_ref != plan.plan_ref,
        observation.policy_ref != plan.policy_ref,
        observation.capability_ref != plan.capability_ref,
        observation.destination_scope != plan.destination_scope,
    ]
    .contains(&true);
    if is_observation_mismatch {
        return LineageGovDiagnostic::ObservationMismatch;
    }
    if !current.policy_current {
        return LineageGovDiagnostic::PolicyStale;
    }
    if !current.all_current() {
        return LineageGovDiagnostic::CurrentnessDenied;
    }
    let Some(mode) = plan.mode else {
        return LineageGovDiagnostic::NonBranchable;
    };
    if mode_requires_ucan(mode) && !current.ucan_verified {
        return LineageGovDiagnostic::UcanCompositionMissing;
    }
    if observation.bearer_material_present {
        return LineageGovDiagnostic::BearerMaterialPresent;
    }
    if observation.receipt_claims_authority {
        return LineageGovDiagnostic::ReceiptAuthorityOverclaim;
    }
    if observation.destination_active {
        return LineageGovDiagnostic::ObservationMismatch;
    }
    if !complete_evidence(plan, observation) {
        return LineageGovDiagnostic::MissingObligationEvidence;
    }
    debug_assert!(plan.allowed && current.all_current());
    debug_assert!(!observation.bearer_material_present && !observation.destination_active);
    mode_diagnostic(plan, mode, observation)
}

fn mode_diagnostic(
    plan: &LineageGovPlan,
    mode: LineageMode,
    observation: &LineageRealizationObservation,
) -> LineageGovDiagnostic {
    match mode {
        LineageMode::Copyable | LineageMode::Attenuated | LineageMode::ReplaceBeforeActivation => {
            if observation.destination_grant_current {
                LineageGovDiagnostic::Admitted
            } else {
                LineageGovDiagnostic::CurrentnessDenied
            }
        }
        LineageMode::Linear => {
            if observation.source_active || observation.transfer_generation.is_none() {
                LineageGovDiagnostic::LinearOwnershipAmbiguous
            } else if observation.destination_grant_current {
                LineageGovDiagnostic::Admitted
            } else {
                LineageGovDiagnostic::CurrentnessDenied
            }
        }
        LineageMode::SimulationOnly => {
            if !observation.simulation_adapter_ref.as_deref().is_some_and(valid_content_ref) {
                LineageGovDiagnostic::SimulationAdapterMissing
            } else if !observation.simulation_adapter_deterministic {
                LineageGovDiagnostic::SimulationLiveFallback
            } else {
                LineageGovDiagnostic::Admitted
            }
        }
        LineageMode::PromotionGated => promotion_mode_diagnostic(plan, observation),
        LineageMode::NonBranchable => LineageGovDiagnostic::NonBranchable,
    }
}

fn promotion_mode_diagnostic(
    plan: &LineageGovPlan,
    observation: &LineageRealizationObservation,
) -> LineageGovDiagnostic {
    let (Some(reservation_ref), Some(admission)) =
        (observation.release_reservation_ref.as_deref(), observation.promotion_admission.as_ref())
    else {
        return LineageGovDiagnostic::PromotionReservationMissing;
    };
    if reservation_ref != admission.reservation_ref {
        return LineageGovDiagnostic::ObservationMismatch;
    }
    if let Err(diagnostic) = super::promotion::validate_lineage_rollout_admission(plan, admission) {
        return diagnostic;
    }
    if observation.destination_grant_current {
        LineageGovDiagnostic::Admitted
    } else {
        LineageGovDiagnostic::CurrentnessDenied
    }
}

fn complete_evidence(plan: &LineageGovPlan, observation: &LineageRealizationObservation) -> bool {
    if observation.evidence_refs.len() > MAXIMUM_REALIZATION_EVIDENCE
        || observation.evidence_refs.iter().any(|evidence| !valid_content_ref(evidence))
    {
        return false;
    }
    let unique = observation.evidence_refs.iter().collect::<alloc::collections::BTreeSet<_>>();
    if unique.len() != observation.evidence_refs.len() {
        return false;
    }
    let required = plan
        .obligations
        .iter()
        .filter(|obligation| **obligation != LineageObligation::DenyActivation)
        .count();
    observation.evidence_refs.len() >= required
}

const fn mode_requires_ucan(mode: LineageMode) -> bool {
    matches!(
        mode,
        LineageMode::Copyable | LineageMode::Attenuated | LineageMode::Linear | LineageMode::PromotionGated
    )
}

struct EnablementRefs<'a> {
    plan_ref: &'a str,
    operation_ref: &'a str,
    current_ref: &'a str,
}

fn enablement_identity(refs: EnablementRefs<'_>, is_allowed: bool, diagnostic: LineageGovDiagnostic) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(ACTIVATION_IDENTITY_DOMAIN);
    for value in [
        refs.plan_ref,
        refs.operation_ref,
        refs.current_ref,
        if is_allowed { "allowed" } else { "denied" },
        diagnostic_text(diagnostic),
    ] {
        update_identity_text(&mut hasher, value);
    }
    format!("blake3:{}", hasher.finalize().to_hex())
}

fn update_identity_text(hasher: &mut blake3::Hasher, value: &str) {
    let len_bytes = match u64::try_from(value.len()) {
        Ok(value) => value,
        Err(_) => {
            let fallback = b"length-overflow";
            let Ok(fallback_bytes) = u64::try_from(fallback.len()) else {
                return;
            };
            hasher.update(&fallback_bytes.to_le_bytes());
            hasher.update(fallback);
            return;
        }
    };
    hasher.update(&len_bytes.to_le_bytes());
    hasher.update(value.as_bytes());
}

const fn diagnostic_text(diagnostic: LineageGovDiagnostic) -> &'static str {
    match diagnostic {
        LineageGovDiagnostic::Admitted => "admitted",
        LineageGovDiagnostic::InvalidInput => "invalid-input",
        LineageGovDiagnostic::PolicyMalformed => "policy-malformed",
        LineageGovDiagnostic::PolicyStale => "policy-stale",
        LineageGovDiagnostic::MappingLossy => "mapping-lossy",
        LineageGovDiagnostic::CurrentnessDenied => "currentness-denied",
        LineageGovDiagnostic::UcanCompositionMissing => "ucan-composition-missing",
        LineageGovDiagnostic::ScopeWidened => "scope-widened",
        LineageGovDiagnostic::AttenuationNotNarrower => "attenuation-not-narrower",
        LineageGovDiagnostic::ActionModeMismatch => "action-mode-mismatch",
        LineageGovDiagnostic::NonBranchable => "non-branchable",
        LineageGovDiagnostic::ObservationMismatch => "observation-mismatch",
        LineageGovDiagnostic::MissingObligationEvidence => "missing-obligation-evidence",
        LineageGovDiagnostic::LinearOwnershipAmbiguous => "linear-ownership-ambiguous",
        LineageGovDiagnostic::SimulationAdapterMissing => "simulation-adapter-missing",
        LineageGovDiagnostic::SimulationLiveFallback => "simulation-live-fallback",
        LineageGovDiagnostic::PromotionReservationMissing => "promotion-reservation-missing",
        LineageGovDiagnostic::PromotionDispatchOverclaim => "promotion-dispatch-overclaim",
        LineageGovDiagnostic::BearerMaterialPresent => "bearer-material-present",
        LineageGovDiagnostic::ReceiptAuthorityOverclaim => "receipt-authority-overclaim",
        LineageGovDiagnostic::ActivationDenied => "activation-denied",
        LineageGovDiagnostic::ActivationOutcomeUnknown => "activation-outcome-unknown",
    }
}
