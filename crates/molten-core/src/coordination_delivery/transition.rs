#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod completion;
mod queue;
mod retention;
mod support;

use super::*;

pub struct DispatchStepInput<'a> {
    pub manifest: &'a DispatchManifest,
    pub policy: &'a DispatchRule,
    pub time_profile: &'a crate::fabric_time::AdmittedTimeProfile,
    pub state: &'a DispatchLedger,
    pub request: &'a DispatchCall,
}

pub(super) struct AppliedStep {
    pub(super) kind: DispatchTransitionKind,
    pub(super) item_ref: Option<String>,
    pub(super) token: Option<DispatchToken>,
    pub(super) timer_intents: Vec<DispatchTimerIntent>,
}

#[derive(Clone, Copy)]
pub(super) struct EnqueueFields<'a> {
    pub(super) item_ref: &'a str,
    pub(super) content_ref: &'a str,
    pub(super) metadata_ref: &'a str,
    pub(super) metadata_bytes: u32,
}

// r[impl molten.coordination_delivery.claim_lease]
// r[impl molten.coordination_delivery.fenced_completion]
// r[impl molten.coordination_delivery.retry_dlq_policy]
// r[impl molten.coordination_delivery.logical_time]
#[must_use]
pub fn plan_dispatch_step(input: &DispatchStepInput<'_>) -> DispatchTransition {
    let request_ref = identify_dispatch_request(input.request);
    let before_state_ref = identify_dispatch_state(input.state);
    let step_refs = support::StepContextRefs {
        request_ref: &request_ref,
        state_ref: &before_state_ref,
    };
    if let Some(issue) = validate_step_input(input) {
        return support::denied_step(input.state, step_refs, issue);
    }
    if let Some(existing) = input.state.operations.get(&input.request.operation_id) {
        if existing.request_ref == request_ref {
            return support::duplicate_step(input.state, step_refs, existing);
        }
        return support::denied_step(input.state, step_refs, DispatchError::ConflictingDuplicateOperation);
    }

    let mut next = input.state.clone();
    let applied = match apply_operation(input, &request_ref, &mut next) {
        Ok(applied) => applied,
        Err(issue) => {
            return support::denied_step(input.state, step_refs, issue);
        }
    };
    next.revision = match next.revision.checked_add(1) {
        Some(revision) => revision,
        None => {
            return support::denied_step(input.state, step_refs, DispatchError::ArithmeticOverflow);
        }
    };
    let operation_ref = identify_applied_operation(AppliedOperationInput {
        request_ref: &request_ref,
        operation_kind: input.request.operation.kind(),
        item_ref: applied.item_ref.as_deref(),
        token_ref: applied.token.as_ref().map(|token| token.token_ref.as_str()),
    });
    next.operations.insert(input.request.operation_id.clone(), AppliedDispatchOperation {
        request_ref: request_ref.clone(),
        operation_ref: operation_ref.clone(),
        operation_kind: input.request.operation.kind().to_string(),
        item_ref: applied.item_ref,
        token_ref: applied.token.as_ref().map(|token| token.token_ref.clone()),
    });
    if validate_dispatch_state(&next, input.manifest, input.policy).is_err() {
        return support::denied_step(input.state, step_refs, DispatchError::InvalidState);
    }
    let after_state_ref = identify_dispatch_state(&next);
    debug_assert_eq!(next.revision, input.state.revision.saturating_add(1));
    debug_assert_ne!(before_state_ref, after_state_ref);
    DispatchTransition {
        schema: DELIVERY_TRANSITION_SCHEMA.to_string(),
        decision: DispatchDecisionKind::Applied,
        kind: applied.kind,
        request_ref,
        operation_ref,
        before_state_ref,
        after_state_ref,
        next_state: next,
        token: applied.token,
        timer_intents: applied.timer_intents,
        issue: None,
        prior_operation_ref: None,
        worker_dispatch_authorized: false,
        external_effect_exactly_once: false,
    }
}

fn validate_step_input(input: &DispatchStepInput<'_>) -> Option<DispatchError> {
    if validate_dispatch_rule(input.policy).is_err() {
        return Some(DispatchError::InvalidPolicy);
    }
    if validate_dispatch_manifest(input.manifest, input.policy).is_err() {
        return Some(DispatchError::InvalidManifest);
    }
    if validate_dispatch_state(input.state, input.manifest, input.policy).is_err() {
        return Some(DispatchError::InvalidState);
    }
    if let Err(issues) = validate_dispatch_request(input.request, input.state, input.manifest, input.policy) {
        return issues.into_iter().next();
    }
    if input.time_profile.profile_ref != input.manifest.time_profile_ref {
        return Some(DispatchError::LogicalTimeProfileMismatch);
    }
    if !input.time_profile.supported_domains.contains(&crate::fabric_time::TimeDomain::Logical) {
        return Some(DispatchError::LogicalTimeRequired);
    }
    debug_assert_eq!(input.time_profile.profile_ref, input.manifest.time_profile_ref);
    debug_assert!(input.time_profile.supported_domains.contains(&crate::fabric_time::TimeDomain::Logical));
    None
}

fn apply_operation(
    input: &DispatchStepInput<'_>,
    request_ref: &str,
    next: &mut DispatchLedger,
) -> Result<AppliedStep, DispatchError> {
    match &input.request.operation {
        DispatchOperation::Enqueue {
            item_ref,
            content_ref,
            metadata_ref,
            metadata_bytes,
        } => queue::enqueue(input, next, EnqueueFields {
            item_ref,
            content_ref,
            metadata_ref,
            metadata_bytes: *metadata_bytes,
        }),
        DispatchOperation::Claim => queue::claim(input, request_ref, next),
        DispatchOperation::Acknowledge { token } => completion::acknowledge(input, next, token),
        DispatchOperation::NegativeAcknowledge { token, failure_class } => {
            completion::negative_acknowledge(input, next, token, failure_class)
        }
        DispatchOperation::ExtendLease { token } => completion::extend_lease(input, next, token),
        DispatchOperation::ExpireLease { token } => completion::expire_lease(input, next, token),
        DispatchOperation::Redrive { item_ref } => retention::redrive(input, next, item_ref),
        DispatchOperation::CleanupDeadLetter { through_tick } => {
            retention::cleanup_dead_letter(input, next, *through_tick)
        }
    }
}
