use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_ledger_collections(
    state: &DispatchLedger,
    policy: &DispatchRule,
    issues: &mut Vec<DispatchError>,
) {
    let before = issues.len();
    if exceeds_bound(state.ready.len(), policy.ready_max_items) {
        issues.push(DispatchError::ReadyCapacityExceeded);
    }
    if exceeds_bound(state.in_flight.len(), policy.in_flight_max_items) {
        issues.push(DispatchError::InFlightCapacityExceeded);
    }
    if exceeds_bound(state.dead_letter.len(), policy.dead_letter_max_items) {
        issues.push(DispatchError::DeadLetterCapacityExceeded);
    }
    let mut item_refs = alloc::collections::BTreeSet::new();
    for (key, ready) in &state.ready {
        validate_item_key(key, &ready.item, policy, &mut item_refs, issues);
    }
    for (key, active) in &state.in_flight {
        validate_item_key(key, &active.item, policy, &mut item_refs, issues);
        if active.token.item_ref != *key || active.token.token_ref != identify_dispatch_token(&active.token) {
            issues.push(DispatchError::InvalidState);
        }
    }
    for (key, dead_letter) in &state.dead_letter {
        validate_item_key(key, &dead_letter.item, policy, &mut item_refs, issues);
    }
    for (key, completed) in &state.completed {
        validate_item_key(key, &completed.item, policy, &mut item_refs, issues);
    }
    if exceeds_bound(state.operations.len(), MAX_DELIVERY_COLLECTION_ITEMS)
        || exceeds_bound(state.attempts.len(), MAX_DELIVERY_COLLECTION_ITEMS)
    {
        issues.push(DispatchError::InvalidState);
    }
    for (item_ref, attempts) in &state.attempts {
        if exceeds_bound(attempts.len(), MAX_DELIVERY_COLLECTION_ITEMS)
            || !valid_dispatch_ref(item_ref)
            || attempts.iter().any(|attempt| {
                attempt.item_ref != *item_ref
                    || !valid_dispatch_id(&attempt.consumer_id)
                    || !valid_failure_class(&attempt.outcome)
                    || !valid_dispatch_ref(&attempt.operation_id)
            })
        {
            issues.push(DispatchError::InvalidState);
        }
    }
    for (operation_id, operation) in &state.operations {
        if !valid_dispatch_ref(operation_id)
            || !valid_dispatch_ref(&operation.request_ref)
            || !valid_dispatch_ref(&operation.operation_ref)
        {
            issues.push(DispatchError::InvalidState);
        }
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(
        item_refs.len()
            <= state
                .ready
                .len()
                .saturating_add(state.in_flight.len())
                .saturating_add(state.dead_letter.len())
                .saturating_add(state.completed.len())
    );
}

fn validate_item_key(
    key: &str,
    item: &DispatchItem,
    policy: &DispatchRule,
    item_refs: &mut alloc::collections::BTreeSet<String>,
    issues: &mut Vec<DispatchError>,
) {
    let has_unique_key = key == item.item_ref && item_refs.insert(key.to_string());
    let has_valid_refs = valid_dispatch_ref(&item.item_ref)
        && valid_dispatch_ref(&item.content_ref)
        && valid_dispatch_ref(&item.metadata_ref);
    let has_valid_item = item.metadata_bytes <= policy.metadata_limit_bytes
        && item.policy_ref == identify_dispatch_policy(policy)
        && item.enqueue_sequence > 0;
    if !has_unique_key || !has_valid_refs || !has_valid_item {
        issues.push(DispatchError::InvalidState);
    }
}
