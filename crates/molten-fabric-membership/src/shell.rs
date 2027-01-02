//! Imperative membership shell that orders admitted external effects.

use super::*;

// r[impl molten.modularity.fabric_boundary.shell]

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedProviderSnapshot {
    pub membership: View,
    pub failures: FailureObservationSet,
    pub reservations: Vec<CapacityReservation>,
}

// r[impl molten.fabric_membership.live_sim_parity]
// r[impl molten.fabric_membership.authority_separation]
pub fn observe_provider(
    provider: &mut dyn MembershipPlacementProvider,
) -> molten_node_host::error::Result<AdmittedProviderSnapshot> {
    let snapshot = provider.snapshot().map_err(molten_node_host::error::Failure::from)?;
    if provider.provider_kind() != snapshot.profile.provider_kind {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "membership provider kind differs from its source profile",
        ));
    }
    let profile = profile(&snapshot.profile)?;
    let membership = canonical_membership_view(
        &profile,
        &snapshot.view,
        &snapshot.descriptors,
        snapshot.observed_now_ticks,
        &snapshot.required_compatibility_ref,
    )?;
    let failures = failure_observations(
        &membership,
        &snapshot.detector_profiles,
        &snapshot.failure_observations,
        snapshot.observed_now_ticks,
    )?;
    debug_assert_eq!(provider.provider_kind(), snapshot.profile.provider_kind);
    debug_assert!(!membership.view_ref.is_empty());
    Ok(AdmittedProviderSnapshot {
        membership,
        failures,
        reservations: snapshot.reservations,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignmentExecutionPhase {
    IntentPersistence,
    RoleEffect,
    CommitPersistence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UncertainAssignmentExecution {
    pub transition: AssignmentTransition,
    pub phase: AssignmentExecutionPhase,
    pub message: String,
    pub intent_ref: Option<String>,
    pub role_effect_ref: Option<String>,
    pub effect_may_have_happened: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignmentExecutionOutcome {
    Committed(AssignmentEnvelope),
    Uncertain(UncertainAssignmentExecution),
}

// r[impl molten.modularity.fabric_boundary.shell.denial]
// r[impl molten.fabric_membership.recruitment]
// r[impl molten.fabric_membership.drain_replace]
// r[impl molten.fabric_membership.evidence]
pub fn execute_assignment_command(
    persistence: &mut dyn AssignmentPersistence,
    lifecycle: &mut dyn ExtensionRoleLifecyclePort,
    current: &RoleAssignment,
    command: &AssignmentCommand,
    authority: &AssignmentAuthoritySnapshot,
) -> std::result::Result<AssignmentExecutionOutcome, Vec<AssignmentIssue>> {
    let authority_issues = validate_assignment_authority(current, authority);
    if !authority_issues.is_empty() {
        return Err(authority_issues);
    }
    let transition = apply_assignment_command(current, command)?;
    let intent_ref = match record_intent_step(persistence, current, &transition) {
        Ok(intent_ref) => intent_ref,
        Err(uncertain) => return Ok(AssignmentExecutionOutcome::Uncertain(*uncertain)),
    };
    let role_effect_ref = match role_effect_step(lifecycle, &transition, &intent_ref) {
        Ok(effect_ref) => effect_ref,
        Err(uncertain) => return Ok(AssignmentExecutionOutcome::Uncertain(*uncertain)),
    };
    Ok(commit_transition_step(persistence, transition, intent_ref, role_effect_ref))
}

fn record_intent_step(
    persistence: &mut dyn AssignmentPersistence,
    current: &RoleAssignment,
    transition: &AssignmentTransition,
) -> std::result::Result<String, Box<UncertainAssignmentExecution>> {
    let intent_ref = persistence.record_intent(current, transition).map_err(|error| {
        Box::new(UncertainAssignmentExecution {
            transition: transition.clone(),
            phase: AssignmentExecutionPhase::IntentPersistence,
            message: error.to_string(),
            intent_ref: None,
            role_effect_ref: None,
            effect_may_have_happened: false,
        })
    })?;
    if !valid_evidence_ref(&intent_ref) {
        return Err(Box::new(UncertainAssignmentExecution {
            transition: transition.clone(),
            phase: AssignmentExecutionPhase::IntentPersistence,
            message: "assignment persistence returned a malformed intent ref".to_string(),
            intent_ref: Some(intent_ref),
            role_effect_ref: None,
            effect_may_have_happened: false,
        }));
    }
    debug_assert!(valid_evidence_ref(&intent_ref));
    debug_assert!(!intent_ref.is_empty());
    Ok(intent_ref)
}

fn role_effect_step(
    lifecycle: &mut dyn ExtensionRoleLifecyclePort,
    transition: &AssignmentTransition,
    intent_ref: &str,
) -> std::result::Result<Option<String>, Box<UncertainAssignmentExecution>> {
    let role_effect_ref = run_role_effect(lifecycle, transition).map_err(|failure| {
        Box::new(UncertainAssignmentExecution {
            transition: transition.clone(),
            phase: AssignmentExecutionPhase::RoleEffect,
            message: failure.message,
            intent_ref: Some(intent_ref.to_string()),
            role_effect_ref: None,
            effect_may_have_happened: failure.effect_may_have_happened,
        })
    })?;
    if role_effect_ref.as_deref().is_some_and(|effect_ref| !valid_evidence_ref(effect_ref)) {
        return Err(Box::new(UncertainAssignmentExecution {
            transition: transition.clone(),
            phase: AssignmentExecutionPhase::RoleEffect,
            message: "extension lifecycle returned a malformed effect ref".to_string(),
            intent_ref: Some(intent_ref.to_string()),
            role_effect_ref,
            effect_may_have_happened: true,
        }));
    }
    debug_assert!(role_effect_ref.as_deref().is_none_or(valid_evidence_ref));
    debug_assert!(!intent_ref.is_empty());
    Ok(role_effect_ref)
}

fn commit_transition_step(
    persistence: &mut dyn AssignmentPersistence,
    transition: AssignmentTransition,
    intent_ref: String,
    role_effect_ref: Option<String>,
) -> AssignmentExecutionOutcome {
    let persistence_ref = match persistence.commit(&transition, &intent_ref, role_effect_ref.as_deref()) {
        Ok(persistence_ref) => persistence_ref,
        Err(error) => {
            return commit_uncertain(CommitUncertainInput {
                transition,
                intent_ref,
                role_effect_ref,
                message: error.to_string(),
            });
        }
    };
    if !valid_evidence_ref(&persistence_ref) {
        return commit_uncertain(CommitUncertainInput {
            transition,
            intent_ref,
            role_effect_ref,
            message: "assignment persistence returned a malformed commit ref".to_string(),
        });
    }
    debug_assert!(valid_evidence_ref(&persistence_ref));
    debug_assert!(!intent_ref.is_empty());
    match assignment_transition(&transition, AssignmentEvidence {
        intent_ref: &intent_ref,
        role_effect_ref: role_effect_ref.as_deref(),
        persistence_ref: &persistence_ref,
    }) {
        Ok(canonical) => AssignmentExecutionOutcome::Committed(canonical),
        Err(error) => commit_uncertain(CommitUncertainInput {
            transition,
            intent_ref,
            role_effect_ref,
            message: format!("canonical assignment evidence failed after commit: {error}"),
        }),
    }
}

struct CommitUncertainInput {
    transition: AssignmentTransition,
    intent_ref: String,
    role_effect_ref: Option<String>,
    message: String,
}

fn commit_uncertain(input: CommitUncertainInput) -> AssignmentExecutionOutcome {
    AssignmentExecutionOutcome::Uncertain(UncertainAssignmentExecution {
        transition: input.transition,
        phase: AssignmentExecutionPhase::CommitPersistence,
        message: input.message,
        intent_ref: Some(input.intent_ref),
        role_effect_ref: input.role_effect_ref,
        effect_may_have_happened: true,
    })
}

fn run_role_effect(
    lifecycle: &mut dyn ExtensionRoleLifecyclePort,
    transition: &AssignmentTransition,
) -> std::result::Result<Option<String>, RoleEffectFailure> {
    let effect = match transition.kind {
        AssignmentCommandKind::Activate => Some(lifecycle.activate(&transition.next)?),
        AssignmentCommandKind::BeginDrain => Some(lifecycle.begin_drain(&transition.next)?),
        AssignmentCommandKind::BeginReplacement => Some(lifecycle.begin_replacement(&transition.next)?),
        AssignmentCommandKind::Release => Some(lifecycle.release(&transition.next)?),
        AssignmentCommandKind::Fail => Some(lifecycle.fail(&transition.next)?),
        AssignmentCommandKind::Quarantine => Some(lifecycle.quarantine(&transition.next)?),
        AssignmentCommandKind::Reserve | AssignmentCommandKind::Assign | AssignmentCommandKind::Acknowledge => None,
    };
    Ok(effect)
}

fn valid_evidence_ref(value: &str) -> bool {
    const BLAKE3_PREFIX: &str = "blake3:";
    const BLAKE3_HEX_LENGTH: usize = 64;
    value.strip_prefix(BLAKE3_PREFIX).is_some_and(|hex| {
        hex.len() == BLAKE3_HEX_LENGTH && hex.chars().all(|character| matches!(character, '0'..='9' | 'a'..='f'))
    })
}
