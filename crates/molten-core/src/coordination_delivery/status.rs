use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub struct PhaseProjectionInput<'a> {
    pub policy: &'a DispatchRule,
    pub requested_max_items: u32,
    pub resource_refs: &'a [String],
    pub evidence_refs: &'a [String],
}

// r[impl molten.coordination_delivery.content_refs]
#[must_use]
pub fn plan_dispatch_worker_dispatch(
    active: &ActiveDispatch,
    admission: &DispatchWorkerAdmission,
) -> DispatchWorkerPlan {
    let is_reference_set_valid = !admission.evidence_refs.is_empty()
        && admission.evidence_refs.iter().all(|reference| valid_dispatch_ref(reference));
    let is_admitted = admission.content_verified
        && admission.provenance_current
        && admission.authority_current
        && admission.policy_current
        && admission.resource_admitted
        && admission.execution_admitted
        && is_reference_set_valid;
    let plan = DispatchWorkerPlan {
        schema: DELIVERY_WORKER_PLAN_SCHEMA.to_string(),
        admitted: is_admitted,
        delivery_id: active.token.delivery_id.clone(),
        item_ref: active.item.item_ref.clone(),
        content_ref: active.item.content_ref.clone(),
        issue: (!is_admitted).then_some(DispatchError::WorkerAdmissionIncomplete),
        external_effect_authorized: false,
        exact_once_claimed: false,
    };
    debug_assert_eq!(plan.admitted, plan.issue.is_none());
    debug_assert!(!plan.external_effect_authorized && !plan.exact_once_claimed);
    plan
}

// r[impl molten.coordination_delivery.retry_dlq_policy]
pub fn project_dispatch_phase(
    state: &DispatchLedger,
    input: &PhaseProjectionInput<'_>,
) -> Result<DispatchStatus, DispatchError> {
    let has_valid_limit = input.requested_max_items > 0 && input.requested_max_items <= input.policy.status_max_items;
    let has_valid_refs = !input.resource_refs.is_empty()
        && !input.evidence_refs.is_empty()
        && input.resource_refs.iter().chain(input.evidence_refs).all(|reference| valid_dispatch_ref(reference));
    if !has_valid_limit || !has_valid_refs {
        return Err(DispatchError::InvalidPolicy);
    }
    let mut active_claims = state
        .in_flight
        .values()
        .map(|active| ActiveDispatchStatus {
            item_ref: active.item.item_ref.clone(),
            delivery_id: active.token.delivery_id.clone(),
            consumer_id: active.token.consumer_id.clone(),
            attempt: active.token.attempt,
            visibility_deadline_tick: active.token.visibility_deadline_tick,
        })
        .collect::<Vec<_>>();
    active_claims.sort_by(|left, right| {
        (left.visibility_deadline_tick, &left.item_ref, &left.delivery_id).cmp(&(
            right.visibility_deadline_tick,
            &right.item_ref,
            &right.delivery_id,
        ))
    });
    let requested_max = usize::try_from(input.requested_max_items).map_err(|_| DispatchError::ArithmeticOverflow)?;
    let is_truncated = active_claims.len() > requested_max;
    active_claims.truncate(requested_max);
    let retry_count = state.ready.values().filter(|ready| ready.attempts_in_cycle > 0).count();
    let failed_attempt_count =
        state.attempts.values().flatten().filter(|attempt| attempt.outcome != "acknowledged").count();
    let mut resource_refs = input.resource_refs.to_vec();
    resource_refs.sort();
    resource_refs.dedup();
    let mut evidence_refs = input.evidence_refs.to_vec();
    evidence_refs.sort();
    evidence_refs.dedup();
    debug_assert!(active_claims.len() <= requested_max);
    debug_assert!(!resource_refs.is_empty() && !evidence_refs.is_empty());
    Ok(DispatchStatus {
        schema: DELIVERY_STATUS_SCHEMA.to_string(),
        queue_id: state.queue_id.clone(),
        state_ref: identify_dispatch_state(state),
        revision: state.revision,
        policy_ref: state.policy_ref.clone(),
        maximum_attempts: input.policy.maximum_attempts,
        ready_count: bounded_count(state.ready.len())?,
        retry_count: bounded_count(retry_count)?,
        in_flight_count: bounded_count(state.in_flight.len())?,
        dead_letter_count: bounded_count(state.dead_letter.len())?,
        completed_count: bounded_count(state.completed.len())?,
        failed_attempt_count: bounded_count(failed_attempt_count)?,
        active_claims,
        resource_refs,
        evidence_refs,
        truncated: is_truncated,
        payloads_rendered: false,
    })
}

fn bounded_count(count: usize) -> Result<u32, DispatchError> {
    u32::try_from(count).map_err(|_| DispatchError::ArithmeticOverflow)
}
