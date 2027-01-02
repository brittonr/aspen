use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Clone, Copy)]
#[octet::sealed_enum]
pub(super) enum ActiveLeaseCheck {
    StrictOwnerAndUnexpired,
    AnyActive,
}

pub(super) fn current_active(
    input: &DispatchStepInput<'_>,
    next: &DispatchLedger,
    token: &DispatchToken,
    check: ActiveLeaseCheck,
) -> Result<ActiveDispatch, DispatchError> {
    let active = next.in_flight.get(&token.item_ref).ok_or(DispatchError::ItemNotFound)?;
    if active.token != *token {
        return Err(DispatchError::TokenMismatch);
    }
    let is_strict = match check {
        ActiveLeaseCheck::StrictOwnerAndUnexpired => true,
        ActiveLeaseCheck::AnyActive => false,
    };
    if is_strict
        && input.request.actor_id != token.consumer_id
        && !input.request.authority_refs.contains(&input.policy.completion_authority_ref)
    {
        return Err(DispatchError::WrongOwner);
    }
    if is_strict && input.request.logical_tick >= token.visibility_deadline_tick {
        return Err(DispatchError::LeaseExpired);
    }
    debug_assert_eq!(active.token, *token);
    debug_assert!(!is_strict || input.request.logical_tick < token.visibility_deadline_tick);
    Ok(active.clone())
}

pub(super) fn dead_letter(
    input: &DispatchStepInput<'_>,
    next: &mut DispatchLedger,
    item: DispatchItem,
    token: &DispatchToken,
    reason: &str,
) -> Result<u64, DispatchError> {
    if collection_at_capacity(next.dead_letter.len(), input.policy.dead_letter_max_items) {
        return Err(DispatchError::DeadLetterCapacityExceeded);
    }
    let total_attempts = attempt_count(next, &token.item_ref)?;
    next.dead_letter.insert(token.item_ref.clone(), DeadLetterDispatch {
        item,
        entered_at_tick: input.request.logical_tick,
        cycle: token.cycle,
        attempts_in_cycle: token.attempt,
        total_attempts,
        reason: reason.to_string(),
    });
    input
        .request
        .logical_tick
        .checked_add(input.policy.dead_letter_retention_ticks)
        .ok_or(DispatchError::ArithmeticOverflow)
}

pub(super) fn append_attempt(
    next: &mut DispatchLedger,
    token: &DispatchToken,
    request: &DispatchCall,
    outcome: &str,
) -> Result<(), DispatchError> {
    let attempts = next.attempts.entry(token.item_ref.clone()).or_default();
    if collection_at_capacity(attempts.len(), MAX_DELIVERY_COLLECTION_ITEMS) {
        return Err(DispatchError::AttemptLimitExceeded);
    }
    attempts.push(DispatchAttempt {
        delivery_id: token.delivery_id.clone(),
        item_ref: token.item_ref.clone(),
        consumer_id: token.consumer_id.clone(),
        attempt: token.attempt,
        cycle: token.cycle,
        outcome: outcome.to_string(),
        operation_id: request.operation_id.clone(),
        observed_at_tick: request.logical_tick,
    });
    Ok(())
}

pub(super) fn attempt_count(state: &DispatchLedger, item_ref: &str) -> Result<u64, DispatchError> {
    let count = state.attempts.get(item_ref).map_or(0, Vec::len);
    u64::try_from(count).map_err(|_| DispatchError::ArithmeticOverflow)
}

pub(super) fn select_ready_item(
    state: &DispatchLedger,
    ordering: DispatchOrdering,
    logical_tick: u64,
) -> Result<String, DispatchError> {
    if state.ready.is_empty() {
        return Err(DispatchError::QueueEmpty);
    }
    let mut ready = state.ready.values().collect::<Vec<_>>();
    ready.sort_by(|left, right| {
        (left.item.enqueue_sequence, &left.item.item_ref).cmp(&(right.item.enqueue_sequence, &right.item.item_ref))
    });
    let selected = match ordering {
        DispatchOrdering::StrictFifo => ready.first().copied().filter(|entry| entry.eligible_at_tick <= logical_tick),
        DispatchOrdering::RetryInterleaving => ready.into_iter().find(|entry| entry.eligible_at_tick <= logical_tick),
    };
    selected.map(|entry| entry.item.item_ref.clone()).ok_or(DispatchError::NoEligibleItem)
}

pub(super) fn visibility_deadline(input: &DispatchStepInput<'_>) -> Result<u64, DispatchError> {
    add_logical_duration(input, LogicalOffset {
        start: input.request.logical_tick,
        ticks: input.policy.visibility_lease_ticks,
    })
}

pub(super) fn retry_deadline(input: &DispatchStepInput<'_>, token: &DispatchToken) -> Result<u64, DispatchError> {
    let now = logical_time(input);
    let retry_index = token.attempt.saturating_sub(1);
    let plan = crate::fabric_time::plan_retry(input.time_profile, crate::fabric_time::RetryInput {
        active_generation: input.request.service_generation,
        subject_id: &token.item_ref,
        generation: input.request.service_generation,
        now: &now,
        attempt: retry_index,
        policy: crate::fabric_time::RetryPolicy {
            maximum_attempts: input.policy.maximum_attempts,
            base_backoff_ticks: input.policy.retry_base_backoff_ticks,
            maximum_backoff_ticks: input.policy.retry_maximum_backoff_ticks,
            backoff: match input.policy.retry_backoff {
                DispatchBackoff::Fixed => crate::fabric_time::RetryBackoff::Fixed,
                DispatchBackoff::Exponential => crate::fabric_time::RetryBackoff::Exponential,
            },
            jitter: crate::fabric_time::RetryJitter::None,
        },
        entropy_jitter_ticks: None,
    })
    .map_err(|_| DispatchError::ArithmeticOverflow)?;
    let target = plan.deadline.target.ticks();
    debug_assert!(target >= input.request.logical_tick);
    debug_assert_eq!(plan.deadline.subject_id, token.item_ref);
    Ok(target)
}

struct LogicalOffset {
    start: u64,
    ticks: u64,
}

fn add_logical_duration(input: &DispatchStepInput<'_>, offset: LogicalOffset) -> Result<u64, DispatchError> {
    let start = crate::fabric_time::TimeValue::Logical(crate::fabric_time::LogicalEventTime {
        profile_ref: input.request.time_profile_ref.clone(),
        position: offset.start,
    });
    let duration = crate::fabric_time::CheckedDuration {
        profile_ref: input.request.time_profile_ref.clone(),
        domain: crate::fabric_time::TimeDomain::Logical,
        ticks: offset.ticks,
    };
    crate::fabric_time::checked_add_duration(input.time_profile, &start, &duration)
        .map(|value| value.ticks())
        .map_err(|_| DispatchError::ArithmeticOverflow)
}

fn logical_time(input: &DispatchStepInput<'_>) -> crate::fabric_time::TimeValue {
    crate::fabric_time::TimeValue::Logical(crate::fabric_time::LogicalEventTime {
        profile_ref: input.request.time_profile_ref.clone(),
        position: input.request.logical_tick,
    })
}

pub(super) fn timer_intent(
    kind: DispatchTimerIntentKind,
    item_ref: &str,
    delivery_id: Option<&str>,
    deadline_tick: u64,
    request: &DispatchCall,
) -> DispatchTimerIntent {
    DispatchTimerIntent {
        kind,
        timer_id: identify_dispatch_timer(TimerDigestInput {
            kind,
            item_ref,
            delivery_id,
            deadline_tick,
            service_generation: request.service_generation,
            consistency_epoch: request.consistency_epoch,
        }),
        item_ref: item_ref.to_string(),
        delivery_id: delivery_id.map(str::to_string),
        deadline_tick,
        service_generation: request.service_generation,
        consistency_epoch: request.consistency_epoch,
    }
}

pub(super) fn contains_item(state: &DispatchLedger, item_ref: &str) -> bool {
    state.ready.contains_key(item_ref)
        || state.in_flight.contains_key(item_ref)
        || state.dead_letter.contains_key(item_ref)
        || state.completed.contains_key(item_ref)
}

pub(super) fn collection_at_capacity(count: usize, max_items: u32) -> bool {
    u32::try_from(count).map_or(true, |count| count >= max_items)
}

#[derive(Clone, Copy)]
pub(super) struct StepContextRefs<'a> {
    pub(super) request_ref: &'a str,
    pub(super) state_ref: &'a str,
}

// r[impl molten.audit_f08.original_binding]
// r[impl molten.audit_f08.unavailable_result]
pub(super) fn duplicate_step(
    state: &DispatchLedger,
    refs: StepContextRefs<'_>,
    existing: &AppliedDispatchOperation,
) -> DispatchTransition {
    DispatchTransition {
        schema: DELIVERY_TRANSITION_SCHEMA.to_string(),
        decision: DispatchDecisionKind::DuplicateReplay,
        kind: DispatchTransitionKind::DuplicateReplay,
        request_ref: refs.request_ref.to_string(),
        operation_ref: existing.operation_ref.clone(),
        before_state_ref: refs.state_ref.to_string(),
        after_state_ref: refs.state_ref.to_string(),
        next_state: state.clone(),
        token: existing
            .item_ref
            .as_ref()
            .and_then(|item_ref| state.in_flight.get(item_ref))
            .filter(|active| existing.token_ref.as_deref() == Some(active.token.token_ref.as_str()))
            .map(|active| active.token.clone()),
        timer_intents: Vec::new(),
        issue: None,
        prior_operation_ref: Some(existing.operation_ref.clone()),
        worker_dispatch_authorized: false,
        external_effect_exactly_once: false,
    }
}

pub(super) fn denied_step(
    state: &DispatchLedger,
    refs: StepContextRefs<'_>,
    issue: DispatchError,
) -> DispatchTransition {
    DispatchTransition {
        schema: DELIVERY_TRANSITION_SCHEMA.to_string(),
        decision: DispatchDecisionKind::Denied,
        kind: DispatchTransitionKind::DeniedPreserve,
        request_ref: refs.request_ref.to_string(),
        operation_ref: identify_applied_operation(AppliedOperationInput {
            request_ref: refs.request_ref,
            operation_kind: "denied",
            item_ref: None,
            token_ref: None,
        }),
        before_state_ref: refs.state_ref.to_string(),
        after_state_ref: refs.state_ref.to_string(),
        next_state: state.clone(),
        token: None,
        timer_intents: Vec::new(),
        issue: Some(issue),
        prior_operation_ref: None,
        worker_dispatch_authorized: false,
        external_effect_exactly_once: false,
    }
}
