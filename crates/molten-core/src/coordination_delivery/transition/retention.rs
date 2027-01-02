use super::support::*;
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn redrive(
    input: &DispatchStepInput<'_>,
    next: &mut DispatchLedger,
    item_ref: &str,
) -> Result<AppliedStep, DispatchError> {
    if !input.request.authority_refs.contains(&input.policy.redrive_authority_ref) {
        return Err(DispatchError::RedriveAuthorityRequired);
    }
    if collection_at_capacity(next.ready.len(), input.policy.ready_max_items) {
        return Err(DispatchError::ReadyCapacityExceeded);
    }
    let dead_letter = next.dead_letter.remove(item_ref).ok_or(DispatchError::ItemNotFound)?;
    let cycle = dead_letter.cycle.checked_add(1).ok_or(DispatchError::ArithmeticOverflow)?;
    let sequence = next.next_sequence;
    next.next_sequence = sequence.checked_add(1).ok_or(DispatchError::ArithmeticOverflow)?;
    let mut item = dead_letter.item;
    item.enqueue_sequence = sequence;
    next.ready.insert(item_ref.to_string(), ReadyDispatch {
        item,
        eligible_at_tick: input.request.logical_tick,
        cycle,
        attempts_in_cycle: 0,
    });
    let retention_deadline = dead_letter
        .entered_at_tick
        .checked_add(input.policy.dead_letter_retention_ticks)
        .ok_or(DispatchError::ArithmeticOverflow)?;
    debug_assert!(!next.dead_letter.contains_key(item_ref));
    debug_assert!(next.ready.contains_key(item_ref));
    Ok(AppliedStep {
        kind: DispatchTransitionKind::Redriven,
        item_ref: Some(item_ref.to_string()),
        token: None,
        timer_intents: vec![timer_intent(
            DispatchTimerIntentKind::CancelDeadLetterRetention,
            item_ref,
            None,
            retention_deadline,
            input.request,
        )],
    })
}

pub(super) fn cleanup_dead_letter(
    input: &DispatchStepInput<'_>,
    next: &mut DispatchLedger,
    through_tick: u64,
) -> Result<AppliedStep, DispatchError> {
    if !input.request.authority_refs.contains(&input.policy.retention_authority_ref) {
        return Err(DispatchError::RetentionAuthorityRequired);
    }
    if through_tick > input.request.logical_tick {
        return Err(DispatchError::RetentionNotExpired);
    }
    let mut removed = Vec::with_capacity(next.dead_letter.len());
    for (item_ref, dead_letter) in &next.dead_letter {
        let expiry = dead_letter
            .entered_at_tick
            .checked_add(input.policy.dead_letter_retention_ticks)
            .ok_or(DispatchError::ArithmeticOverflow)?;
        if expiry <= through_tick {
            removed.push((item_ref.clone(), expiry));
        }
    }
    if removed.is_empty() {
        return Err(DispatchError::RetentionNotExpired);
    }
    let timer_intents = removed
        .iter()
        .map(|(item_ref, deadline)| {
            timer_intent(DispatchTimerIntentKind::CancelDeadLetterRetention, item_ref, None, *deadline, input.request)
        })
        .collect();
    for (item_ref, _) in &removed {
        next.dead_letter.remove(item_ref);
    }
    debug_assert!(!removed.is_empty());
    debug_assert!(removed.iter().all(|(item_ref, _)| !next.dead_letter.contains_key(item_ref)));
    Ok(AppliedStep {
        kind: DispatchTransitionKind::DeadLetterCleaned,
        item_ref: None,
        token: None,
        timer_intents,
    })
}
