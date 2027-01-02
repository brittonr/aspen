use super::support::*;
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn enqueue(
    input: &DispatchStepInput<'_>,
    next: &mut DispatchLedger,
    fields: EnqueueFields<'_>,
) -> Result<AppliedStep, DispatchError> {
    if contains_item(next, fields.item_ref) {
        return Err(DispatchError::ItemAlreadyExists);
    }
    if collection_at_capacity(next.ready.len(), input.policy.ready_max_items) {
        return Err(DispatchError::ReadyCapacityExceeded);
    }
    if fields.metadata_bytes > input.policy.metadata_limit_bytes {
        return Err(DispatchError::MetadataLimitExceeded);
    }
    let sequence = next.next_sequence;
    next.next_sequence = sequence.checked_add(1).ok_or(DispatchError::ArithmeticOverflow)?;
    let item = DispatchItem {
        item_ref: fields.item_ref.to_string(),
        content_ref: fields.content_ref.to_string(),
        metadata_ref: fields.metadata_ref.to_string(),
        metadata_bytes: fields.metadata_bytes,
        enqueue_sequence: sequence,
        policy_ref: next.policy_ref.clone(),
    };
    next.ready.insert(fields.item_ref.to_string(), ReadyDispatch {
        item,
        eligible_at_tick: input.request.logical_tick,
        cycle: INITIAL_DELIVERY_CYCLE,
        attempts_in_cycle: 0,
    });
    debug_assert!(next.ready.contains_key(fields.item_ref));
    debug_assert_eq!(next.next_sequence, sequence.saturating_add(1));
    Ok(AppliedStep {
        kind: DispatchTransitionKind::Enqueued,
        item_ref: Some(fields.item_ref.to_string()),
        token: None,
        timer_intents: Vec::new(),
    })
}

pub(super) fn claim(
    input: &DispatchStepInput<'_>,
    request_ref: &str,
    next: &mut DispatchLedger,
) -> Result<AppliedStep, DispatchError> {
    if collection_at_capacity(next.in_flight.len(), input.policy.in_flight_max_items) {
        return Err(DispatchError::InFlightCapacityExceeded);
    }
    let item_ref = select_ready_item(next, input.policy.ordering, input.request.logical_tick)?;
    let ready = next.ready.remove(&item_ref).ok_or(DispatchError::ItemNotFound)?;
    let attempt = ready.attempts_in_cycle.checked_add(1).ok_or(DispatchError::ArithmeticOverflow)?;
    if attempt > input.policy.maximum_attempts {
        return Err(DispatchError::AttemptLimitExceeded);
    }
    let deadline = visibility_deadline(input)?;
    let fencing_token = next.next_fencing_token;
    next.next_fencing_token = fencing_token.checked_add(1).ok_or(DispatchError::ArithmeticOverflow)?;
    let delivery_id = identify_applied_operation(AppliedOperationInput {
        request_ref,
        operation_kind: "delivery",
        item_ref: Some(&item_ref),
        token_ref: None,
    });
    let mut token = DispatchToken {
        token_ref: String::new(),
        delivery_id: delivery_id.clone(),
        queue_id: next.queue_id.clone(),
        item_ref: item_ref.clone(),
        consumer_id: input.request.actor_id.clone(),
        attempt,
        cycle: ready.cycle,
        fencing_token,
        claimed_at_tick: input.request.logical_tick,
        visibility_deadline_tick: deadline,
        consistency_epoch: input.request.consistency_epoch,
        service_generation: input.request.service_generation,
        policy_ref: next.policy_ref.clone(),
    };
    token.token_ref = identify_dispatch_token(&token);
    next.in_flight.insert(item_ref.clone(), ActiveDispatch {
        item: ready.item,
        token: token.clone(),
    });
    debug_assert!(!next.ready.contains_key(&item_ref));
    debug_assert!(next.in_flight.contains_key(&item_ref));
    Ok(AppliedStep {
        kind: DispatchTransitionKind::Claimed,
        item_ref: Some(item_ref.clone()),
        token: Some(token.clone()),
        timer_intents: vec![timer_intent(
            DispatchTimerIntentKind::ScheduleLeaseExpiry,
            &item_ref,
            Some(&delivery_id),
            deadline,
            input.request,
        )],
    })
}
