use super::support::*;
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn acknowledge(
    input: &DispatchStepInput<'_>,
    next: &mut DispatchLedger,
    token: &DispatchToken,
) -> Result<AppliedStep, DispatchError> {
    let active = current_active(input, next, token, ActiveLeaseCheck::StrictOwnerAndUnexpired)?;
    let item_ref = active.item.item_ref.clone();
    next.in_flight.remove(&item_ref);
    append_attempt(next, token, input.request, "acknowledged")?;
    let total_attempts = attempt_count(next, &item_ref)?;
    next.completed.insert(item_ref.clone(), CompletedDispatch {
        item: active.item,
        delivery_id: token.delivery_id.clone(),
        acknowledged_at_tick: input.request.logical_tick,
        total_attempts,
    });
    debug_assert!(!next.in_flight.contains_key(&item_ref));
    debug_assert!(next.completed.contains_key(&item_ref));
    Ok(AppliedStep {
        kind: DispatchTransitionKind::Acknowledged,
        item_ref: Some(item_ref.clone()),
        token: Some(token.clone()),
        timer_intents: vec![timer_intent(
            DispatchTimerIntentKind::CancelLeaseExpiry,
            &item_ref,
            Some(&token.delivery_id),
            token.visibility_deadline_tick,
            input.request,
        )],
    })
}

pub(super) fn negative_acknowledge(
    input: &DispatchStepInput<'_>,
    next: &mut DispatchLedger,
    token: &DispatchToken,
    failure_class: &str,
) -> Result<AppliedStep, DispatchError> {
    let active = current_active(input, next, token, ActiveLeaseCheck::StrictOwnerAndUnexpired)?;
    if input.policy.poison_failure_classes.contains(failure_class)
        && input.policy.poison_item_handling == PoisonItemHandling::RetainInFlight
    {
        return Err(DispatchError::PoisonItemRetained);
    }
    if !input.policy.retryable_failure_classes.contains(failure_class)
        && !input.policy.poison_failure_classes.contains(failure_class)
    {
        return Err(DispatchError::FailureClassUnsupported);
    }
    next.in_flight.remove(&token.item_ref);
    append_attempt(next, token, input.request, failure_class)?;
    let mut timer_intents = vec![timer_intent(
        DispatchTimerIntentKind::CancelLeaseExpiry,
        &token.item_ref,
        Some(&token.delivery_id),
        token.visibility_deadline_tick,
        input.request,
    )];
    let should_dead_letter =
        input.policy.poison_failure_classes.contains(failure_class) || token.attempt >= input.policy.maximum_attempts;
    if should_dead_letter {
        let retention_deadline = dead_letter(input, next, active.item, token, failure_class)?;
        timer_intents.push(timer_intent(
            DispatchTimerIntentKind::ScheduleDeadLetterRetention,
            &token.item_ref,
            Some(&token.delivery_id),
            retention_deadline,
            input.request,
        ));
        debug_assert!(!next.in_flight.contains_key(&token.item_ref));
        debug_assert!(next.dead_letter.contains_key(&token.item_ref));
        return Ok(AppliedStep {
            kind: DispatchTransitionKind::DeadLettered,
            item_ref: Some(token.item_ref.clone()),
            token: Some(token.clone()),
            timer_intents,
        });
    }
    schedule_retry_dispatch(input, next, active.item, token, timer_intents)
}

fn schedule_retry_dispatch(
    input: &DispatchStepInput<'_>,
    next: &mut DispatchLedger,
    item: DispatchItem,
    token: &DispatchToken,
    mut timer_intents: Vec<DispatchTimerIntent>,
) -> Result<AppliedStep, DispatchError> {
    let retry_deadline = retry_deadline(input, token)?;
    let retry_count = next.ready.values().filter(|ready| ready.attempts_in_cycle > 0).count();
    if collection_at_capacity(next.ready.len(), input.policy.ready_max_items)
        || collection_at_capacity(retry_count, input.policy.retry_max_items)
    {
        return Err(DispatchError::ReadyCapacityExceeded);
    }
    next.ready.insert(token.item_ref.clone(), ReadyDispatch {
        item,
        eligible_at_tick: retry_deadline,
        cycle: token.cycle,
        attempts_in_cycle: token.attempt,
    });
    timer_intents.push(timer_intent(
        DispatchTimerIntentKind::ScheduleRetryEligibility,
        &token.item_ref,
        Some(&token.delivery_id),
        retry_deadline,
        input.request,
    ));
    debug_assert!(next.ready.contains_key(&token.item_ref));
    debug_assert!(retry_deadline >= input.request.logical_tick);
    Ok(AppliedStep {
        kind: DispatchTransitionKind::RetryScheduled,
        item_ref: Some(token.item_ref.clone()),
        token: Some(token.clone()),
        timer_intents,
    })
}

pub(super) fn extend_lease(
    input: &DispatchStepInput<'_>,
    next: &mut DispatchLedger,
    token: &DispatchToken,
) -> Result<AppliedStep, DispatchError> {
    let active = current_active(input, next, token, ActiveLeaseCheck::StrictOwnerAndUnexpired)?;
    let new_deadline = visibility_deadline(input)?;
    if new_deadline <= token.visibility_deadline_tick {
        return Err(DispatchError::LeaseExpired);
    }
    let mut next_token = token.clone();
    next_token.visibility_deadline_tick = new_deadline;
    next_token.token_ref = identify_dispatch_token(&next_token);
    next.in_flight.insert(token.item_ref.clone(), ActiveDispatch {
        item: active.item,
        token: next_token.clone(),
    });
    debug_assert!(new_deadline > token.visibility_deadline_tick);
    debug_assert_ne!(next_token.token_ref, token.token_ref);
    Ok(AppliedStep {
        kind: DispatchTransitionKind::LeaseExtended,
        item_ref: Some(token.item_ref.clone()),
        token: Some(next_token.clone()),
        timer_intents: vec![
            timer_intent(
                DispatchTimerIntentKind::CancelLeaseExpiry,
                &token.item_ref,
                Some(&token.delivery_id),
                token.visibility_deadline_tick,
                input.request,
            ),
            timer_intent(
                DispatchTimerIntentKind::ScheduleLeaseExpiry,
                &token.item_ref,
                Some(&token.delivery_id),
                new_deadline,
                input.request,
            ),
        ],
    })
}

pub(super) fn expire_lease(
    input: &DispatchStepInput<'_>,
    next: &mut DispatchLedger,
    token: &DispatchToken,
) -> Result<AppliedStep, DispatchError> {
    if !input.request.authority_refs.contains(&input.policy.expiry_authority_ref) {
        return Err(DispatchError::ExpiryAuthorityRequired);
    }
    let active = current_active(input, next, token, ActiveLeaseCheck::AnyActive)?;
    if input.request.logical_tick < token.visibility_deadline_tick {
        return Err(DispatchError::LeaseStillActive);
    }
    next.in_flight.remove(&token.item_ref);
    append_attempt(next, token, input.request, "lease-expired")?;
    if token.attempt >= input.policy.maximum_attempts {
        let retention_deadline = dead_letter(input, next, active.item, token, "attempts-exhausted")?;
        return Ok(AppliedStep {
            kind: DispatchTransitionKind::DeadLettered,
            item_ref: Some(token.item_ref.clone()),
            token: Some(token.clone()),
            timer_intents: vec![timer_intent(
                DispatchTimerIntentKind::ScheduleDeadLetterRetention,
                &token.item_ref,
                Some(&token.delivery_id),
                retention_deadline,
                input.request,
            )],
        });
    }
    let retry_deadline = retry_deadline(input, token)?;
    let retry_count = next.ready.values().filter(|ready| ready.attempts_in_cycle > 0).count();
    if collection_at_capacity(next.ready.len(), input.policy.ready_max_items)
        || collection_at_capacity(retry_count, input.policy.retry_max_items)
    {
        return Err(DispatchError::ReadyCapacityExceeded);
    }
    next.ready.insert(token.item_ref.clone(), ReadyDispatch {
        item: active.item,
        eligible_at_tick: retry_deadline,
        cycle: token.cycle,
        attempts_in_cycle: token.attempt,
    });
    debug_assert!(!next.in_flight.contains_key(&token.item_ref));
    debug_assert!(next.ready.contains_key(&token.item_ref));
    Ok(AppliedStep {
        kind: DispatchTransitionKind::RetryScheduled,
        item_ref: Some(token.item_ref.clone()),
        token: Some(token.clone()),
        timer_intents: vec![timer_intent(
            DispatchTimerIntentKind::ScheduleRetryEligibility,
            &token.item_ref,
            Some(&token.delivery_id),
            retry_deadline,
            input.request,
        )],
    })
}
