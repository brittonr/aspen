//! Ordered key-value reads, scans, and atomic batches.

use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.fabric_durability.ordered_store]
pub fn read_ordered<'a>(state: &'a DurableState, key: &[u8]) -> Option<&'a VersionedValue> {
    state.ordered.get(key)
}

// r[impl molten.fabric_durability.ordered_store]
// r[impl molten.fabric_durability.atomic_batch]
pub fn apply_atomic_batch(
    profile: &DurableStateProfile,
    state: &DurableState,
    request: &AtomicBatchRequest,
) -> Result<DurableTransition, Vec<DurabilityIssue>> {
    let mut issues = state_issues(profile, state);
    validate_batch_domain(state, request, &mut issues);
    validate_level(profile, &request.domain, request.durability, &mut issues);
    let operation_count = length_u64(request.mutations.len());
    if operation_count == 0 {
        issues.push(DurabilityIssue::EmptyField("batch-mutations"));
    }
    let maximum_operations = request.domain.max_operations.min(profile.max_batch_operations);
    if operation_count > maximum_operations {
        issues.push(DurabilityIssue::OperationLimitExceeded {
            actual: operation_count,
            maximum: maximum_operations,
        });
    }
    let batch_bytes = validate_mutations(profile, state, &request.mutations, &mut issues);
    let maximum_bytes = request.domain.max_bytes.min(profile.max_operation_bytes);
    if batch_bytes > maximum_bytes {
        issues.push(DurabilityIssue::ByteLimitExceeded {
            actual: batch_bytes,
            maximum: maximum_bytes,
        });
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut next = state.clone();
    let durable_bytes_before = next.durable_bytes;
    for mutation in &request.mutations {
        apply_ordered_mutation(&mut next, mutation)?;
    }
    let ordered_entry_count = length_u64(next.ordered.len());
    if ordered_entry_count > profile.max_ordered_entries {
        return Err(vec![DurabilityIssue::OperationLimitExceeded {
            actual: ordered_entry_count,
            maximum: profile.max_ordered_entries,
        }]);
    }
    next.durable_bytes = ordered_bytes(&next)?
        .checked_add(log_bytes(&next.durable_log)?)
        .ok_or_else(|| vec![DurabilityIssue::CollectionLimitExceeded])?;
    ensure_quota(&next)?;
    let changed_bytes = next.durable_bytes.abs_diff(durable_bytes_before);
    debug_assert!(ordered_entry_count <= profile.max_ordered_entries);
    debug_assert!(operation_count > 0 && operation_count <= maximum_operations);
    Ok(DurableTransition {
        next,
        outcome: if request.durability.is_durable() {
            MutationOutcome::Durable
        } else {
            MutationOutcome::Buffered
        },
        operation: "atomic-ordered-batch".to_string(),
        affected_items: operation_count,
        affected_bytes: changed_bytes,
        retry_safe: false,
        reconciliation_required: false,
    })
}

// r[impl molten.fabric_durability.ordered_store]
pub fn scan_ordered(state: &DurableState, request: &OrderedScanRequest) -> Result<OrderedScanPage, DurabilityIssue> {
    if request.max_entries == 0 {
        return Err(DurabilityIssue::ZeroLimit("scan-limit"));
    }
    if let (Some(start), Some(end)) = (&request.start_inclusive, &request.end_exclusive)
        && start >= end
    {
        return Err(DurabilityIssue::KeyRangeInvalid);
    }
    let max_entries = usize::try_from(request.max_entries).map_err(|_| DurabilityIssue::CollectionLimitExceeded)?;
    let start = request.start_inclusive.as_ref().map_or(core::ops::Bound::Unbounded, core::ops::Bound::Included);
    let end = request.end_exclusive.as_ref().map_or(core::ops::Bound::Unbounded, core::ops::Bound::Excluded);
    // The page never holds more entries than the store does.
    let mut entries = Vec::with_capacity(max_entries.min(state.ordered.len()));
    let mut continuation = None;
    for (key, value) in state.ordered.range::<Vec<u8>, _>((start, end)) {
        if entries.len() == max_entries {
            continuation = Some(key.clone());
            break;
        }
        entries.push((key.clone(), value.clone()));
    }
    debug_assert!(entries.len() <= max_entries);
    debug_assert!(continuation.is_none() || entries.len() == max_entries);
    Ok(OrderedScanPage { entries, continuation })
}

fn validate_batch_domain(
    state: &DurableState,
    request: &AtomicBatchRequest,
    issues: &mut impl VecSink<DurabilityIssue>,
) {
    if request.domain.adapter_id != state.descriptor.adapter_id {
        issues.push_item(DurabilityIssue::CrossAdapterBatch);
    }
    if request.domain.namespace_id != state.descriptor.namespace_id {
        issues.push_item(DurabilityIssue::CrossNamespaceBatch);
    }
    if request.domain != state.descriptor.atomicity_domain {
        issues.push_item(DurabilityIssue::AtomicityDomainMismatch);
    }
    validate_generation(state, request.generation, issues);
    if !request.domain.object_classes.contains(&DurableObjectClass::OrderedValue) {
        issues.push_item(DurabilityIssue::AtomicityDomainMismatch);
    }
}

fn validate_mutations(
    profile: &DurableStateProfile,
    state: &DurableState,
    mutations: &[OrderedMutation],
    issues: &mut impl VecSink<DurabilityIssue>,
) -> u64 {
    mutations.iter().fold(0u64, |bytes, mutation| {
        bytes.saturating_add(validate_one_mutation(profile, state, mutation, issues))
    })
}

fn validate_one_mutation(
    profile: &DurableStateProfile,
    state: &DurableState,
    mutation: &OrderedMutation,
    issues: &mut impl VecSink<DurabilityIssue>,
) -> u64 {
    let (key, value, value_ref, precondition) = match mutation {
        OrderedMutation::Put {
            key,
            value,
            value_ref,
            precondition,
        } => (key, Some(value.as_slice()), Some(value_ref.as_str()), precondition),
        OrderedMutation::Delete { key, precondition } => (key, None, None, precondition),
    };
    if key.is_empty() {
        issues.push_item(DurabilityIssue::EmptyKey);
    }
    let mut bytes = length_u64(key.len());
    if let Some(value) = value {
        validate_payload(profile, state, value, value_ref.unwrap_or_default(), issues);
        bytes = bytes.saturating_add(length_u64(value.len()));
    }
    if !precondition_matches(state.ordered.get(key), precondition) {
        issues.push_item(DurabilityIssue::PreconditionFailed);
    }
    debug_assert_eq!(value.is_some(), matches!(mutation, OrderedMutation::Put { .. }));
    debug_assert!(bytes >= length_u64(key.len()));
    bytes
}

fn precondition_matches(current: Option<&VersionedValue>, precondition: &ValuePrecondition) -> bool {
    match precondition {
        ValuePrecondition::Any => true,
        ValuePrecondition::Missing => current.is_none(),
        ValuePrecondition::Version(expected) => current.is_some_and(|value| value.version == *expected),
        ValuePrecondition::ValueRef(expected) => current.is_some_and(|value| value.value_ref == *expected),
    }
}

fn apply_ordered_mutation(state: &mut DurableState, mutation: &OrderedMutation) -> Result<(), Vec<DurabilityIssue>> {
    match mutation {
        OrderedMutation::Put {
            key, value, value_ref, ..
        } => {
            let version = state
                .ordered
                .get(key)
                .map_or(Ok(SINGLE_AFFECTED_ITEM), |current| {
                    current.version.checked_add(SINGLE_AFFECTED_ITEM).ok_or(DurabilityIssue::VersionOverflow)
                })
                .map_err(|issue| vec![issue])?;
            state.ordered.insert(key.clone(), VersionedValue {
                value: value.clone(),
                value_ref: value_ref.clone(),
                version,
            });
        }
        OrderedMutation::Delete { key, .. } => {
            state.ordered.remove(key);
        }
    }
    debug_assert!(matches!(mutation, OrderedMutation::Delete { .. }) || !state.ordered.is_empty());
    debug_assert!(match mutation {
        OrderedMutation::Put { key, .. } => state.ordered.contains_key(key),
        OrderedMutation::Delete { key, .. } => !state.ordered.contains_key(key),
    });
    Ok(())
}

fn ordered_bytes(state: &DurableState) -> Result<u64, Vec<DurabilityIssue>> {
    state.ordered.iter().try_fold(0u64, |total, (key, value)| {
        let key_bytes = u64::try_from(key.len()).map_err(|_| vec![DurabilityIssue::CollectionLimitExceeded])?;
        let value_bytes =
            u64::try_from(value.value.len()).map_err(|_| vec![DurabilityIssue::CollectionLimitExceeded])?;
        let with_key = checked_add_bytes(ByteSum {
            current: total,
            delta: key_bytes,
        })?;
        checked_add_bytes(ByteSum {
            current: with_key,
            delta: value_bytes,
        })
    })
}

fn log_bytes(log: &[LogRecord]) -> Result<u64, Vec<DurabilityIssue>> {
    log.iter().try_fold(0u64, |total, record| {
        let bytes = u64::try_from(record.value.len()).map_err(|_| vec![DurabilityIssue::CollectionLimitExceeded])?;
        checked_add_bytes(ByteSum {
            current: total,
            delta: bytes,
        })
    })
}
