#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod operations;
mod support;

use super::*;

pub(super) struct EffectDraft {
    pub kind: EntityEffectIntentKind,
    pub wake_ref: Option<String>,
    pub subject_ref: Option<String>,
}

pub(super) struct PlannedChange {
    pub kind: EntityTransitionKind,
    pub next: EntityLedger,
    pub effects: Vec<EffectDraft>,
    pub restored_classes: Vec<SurvivalClass>,
}

pub(super) struct StepRefs {
    pub request_ref: String,
    pub operation_ref: String,
    pub before_state_ref: String,
}

// r[impl molten.addressable_actor.lifecycle]
// r[impl molten.addressable_actor.delivery]
// r[impl molten.addressable_actor.authority]
#[must_use]
pub fn plan_entity_step(profile: &EntitySpec, state: &EntityLedger, request: &EntityCall) -> EntityTransition {
    let refs = step_refs(state, request);
    if let Some(issue) = input_issue(profile, state, request) {
        return preserve_issue(state, &refs, EntityDecision::Denied, issue);
    }
    if let Some(applied) = state.applied_operations.get(&request.operation_id) {
        let issue = (applied.request_ref != refs.request_ref).then_some(EntityError::StateIdentityMismatch);
        return support::duplicate_or_deny(state, &refs, issue);
    }
    if state.applied_operations.len() >= MAX_ACTOR_OPERATIONS {
        return preserve_issue(state, &refs, EntityDecision::Denied, EntityError::OperationCapacityExceeded);
    }
    if state.unknown_effect_ref.is_some() && !matches!(request.operation, EntityOperation::ResolveUnknownEffect { .. })
    {
        return preserve_issue(state, &refs, EntityDecision::Unknown, EntityError::UnknownExternalOutcome);
    }
    if is_completed_event_replay(state, &request.operation) {
        return support::duplicate_or_deny(state, &refs, None);
    }
    let planned = match operations::plan_operation(profile, state, request) {
        Ok(planned) => planned,
        Err(issue) => {
            let decision = decision_for_issue(&issue);
            return preserve_issue(state, &refs, decision, issue);
        }
    };
    debug_assert!(!state.applied_operations.contains_key(&request.operation_id));
    debug_assert!(state.applied_operations.len() < MAX_ACTOR_OPERATIONS);
    support::finish_applied(support::FinishInput {
        state,
        request,
        refs,
        planned,
    })
}

fn step_refs(state: &EntityLedger, request: &EntityCall) -> StepRefs {
    let request_ref = identify_entity_request(request);
    StepRefs {
        operation_ref: identify_entity_operation(&request_ref, &request.operation),
        request_ref,
        before_state_ref: identify_entity_state(state),
    }
}

fn input_issue(profile: &EntitySpec, state: &EntityLedger, request: &EntityCall) -> Option<EntityError> {
    if !validate_entity_profile(profile).is_empty() || state.profile_ref != identify_entity_profile(profile) {
        return Some(EntityError::ProfileIdentityMismatch);
    }
    if !validate_entity_state(state).is_empty() {
        return Some(EntityError::StateIdentityMismatch);
    }
    validate_entity_request(request).into_iter().next().or_else(|| currentness_issue(state, request))
}

fn currentness_issue(state: &EntityLedger, request: &EntityCall) -> Option<EntityError> {
    if request.actor_key_ref != state.actor_key_ref {
        return Some(EntityError::StaleActorKey);
    }
    if request.placement_ref != state.placement_ref {
        return Some(EntityError::StalePlacement);
    }
    if request.extension_generation != state.extension_generation {
        return Some(EntityError::StaleGeneration);
    }
    if request.expected_lifecycle_sequence != state.lifecycle_sequence {
        return Some(EntityError::StaleLifecycleSequence);
    }
    if request.admission.profile_ref != state.profile_ref
        || request.admission.system_extension_manifest_ref != state.system_extension_manifest_ref
        || !request.admission.all_current()
    {
        return Some(EntityError::AdmissionDenied);
    }
    debug_assert_eq!(request.actor_key_ref, state.actor_key_ref);
    debug_assert!(request.admission.all_current());
    None
}

fn preserve_issue(
    state: &EntityLedger,
    refs: &StepRefs,
    decision: EntityDecision,
    issue: EntityError,
) -> EntityTransition {
    support::preserve(support::PreserveInput {
        state,
        refs,
        decision,
        issue,
    })
}

fn is_completed_event_replay(state: &EntityLedger, operation: &EntityOperation) -> bool {
    let EntityOperation::CompleteDelivery { semantic_event_ref, .. } = operation else {
        return false;
    };
    state.completed_event_refs.binary_search(semantic_event_ref).is_ok()
}

const fn decision_for_issue(issue: &EntityError) -> EntityDecision {
    if matches!(issue, EntityError::UnknownExternalOutcome) {
        EntityDecision::Unknown
    } else {
        EntityDecision::Denied
    }
}
