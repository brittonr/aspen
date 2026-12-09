use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.coordination_delivery.retry_dlq_policy]
#[test]
fn retry_waits_for_logical_time_then_exhaustion_enters_the_dlq() {
    let (policy, manifest, claimed_state, first_token) = enqueue_and_claim();
    let nack = request(&manifest, '3', ACTOR_ID, INITIAL_TICK + 1, DeliveryOperation::NegativeAcknowledge {
        token: first_token,
        failure_class: RETRYABLE_FAILURE.to_string(),
    });
    let retry = transition(&manifest, &policy, &claimed_state, &nack);
    assert_eq!(retry.kind, DeliveryTransitionKind::RetryScheduled);
    let retry_entry = retry.next_state.ready.values().next().expect("retry entry");
    let eligible_at = retry_entry.eligible_at_tick;

    let early_claim = request(&manifest, '4', ACTOR_ID, eligible_at - 1, DeliveryOperation::Claim);
    let denied = transition(&manifest, &policy, &retry.next_state, &early_claim);
    assert_eq!(denied.issue, Some(DeliveryIssue::NoEligibleItem));

    let second_claim = request(&manifest, '5', ACTOR_ID, eligible_at, DeliveryOperation::Claim);
    let second = transition(&manifest, &policy, &retry.next_state, &second_claim);
    let second_token = second.token.clone().expect("second token");
    assert_eq!(second_token.attempt, MAX_ATTEMPTS);
    let second_nack = request(&manifest, '6', ACTOR_ID, eligible_at + 1, DeliveryOperation::NegativeAcknowledge {
        token: second_token.clone(),
        failure_class: RETRYABLE_FAILURE.to_string(),
    });
    let dead_letter = transition(&manifest, &policy, &second.next_state, &second_nack);
    assert_eq!(dead_letter.kind, DeliveryTransitionKind::DeadLettered);
    assert!(dead_letter.next_state.dead_letter.contains_key(&second_token.item_ref));
}

// r[verify molten.coordination_delivery.logical_time]
#[test]
fn expiry_requires_current_logical_time_and_exact_expiry_authority() {
    let (policy, manifest, claimed_state, token) = enqueue_and_claim();
    let before = identify_delivery_state(&claimed_state);
    let early = request(&manifest, '3', ACTOR_ID, token.visibility_deadline_tick - 1, DeliveryOperation::ExpireLease {
        token: token.clone(),
    });
    let denied = transition(&manifest, &policy, &claimed_state, &early);
    assert_eq!(denied.issue, Some(DeliveryIssue::ExpiryAuthorityRequired));
    assert_eq!(denied.after_state_ref, before);

    let mut expiry =
        request(&manifest, '4', OTHER_ACTOR_ID, token.visibility_deadline_tick, DeliveryOperation::ExpireLease {
            token,
        });
    expiry.authority_refs.push(policy.expiry_authority_ref.clone());
    let expired = transition(&manifest, &policy, &claimed_state, &expiry);
    assert_eq!(expired.kind, DeliveryTransitionKind::RetryScheduled);
}

// r[verify molten.coordination_delivery.retry_dlq_policy]
#[test]
fn redrive_and_cleanup_require_distinct_authorities() {
    let (policy, manifest, claimed_state, token) = enqueue_and_claim();
    let mut poison = request(&manifest, '3', ACTOR_ID, INITIAL_TICK + 1, DeliveryOperation::NegativeAcknowledge {
        token: token.clone(),
        failure_class: POISON_FAILURE.to_string(),
    });
    poison.authority_refs.push(policy.completion_authority_ref.clone());
    let dead_letter = transition(&manifest, &policy, &claimed_state, &poison);
    assert_eq!(dead_letter.kind, DeliveryTransitionKind::DeadLettered);

    let redrive = request(&manifest, '4', ACTOR_ID, INITIAL_TICK + 2, DeliveryOperation::Redrive {
        item_ref: token.item_ref.clone(),
    });
    let denied = transition(&manifest, &policy, &dead_letter.next_state, &redrive);
    assert_eq!(denied.issue, Some(DeliveryIssue::RedriveAuthorityRequired));

    let mut authorized = redrive;
    authorized.operation_id = reference('5');
    authorized.authority_refs.push(policy.redrive_authority_ref.clone());
    let redriven = transition(&manifest, &policy, &dead_letter.next_state, &authorized);
    assert_eq!(redriven.kind, DeliveryTransitionKind::Redriven);
    assert!(redriven.next_state.ready.contains_key(&token.item_ref));

    let cleanup_tick = INITIAL_TICK + RETENTION_TICKS + CLEANUP_OFFSET_TICKS;
    let mut cleanup = request(&manifest, '6', ACTOR_ID, cleanup_tick, DeliveryOperation::CleanupDeadLetter {
        through_tick: cleanup_tick,
    });
    cleanup.authority_refs.push(policy.retention_authority_ref.clone());
    let cleaned = transition(&manifest, &policy, &dead_letter.next_state, &cleanup);
    assert_eq!(cleaned.kind, DeliveryTransitionKind::DeadLetterCleaned);
    assert!(cleaned.next_state.dead_letter.is_empty());
}
