//! Durable log appends, flushes, truncation, reads, and scans.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn validate_append_log(
    profile: &DurableStateProfile,
    state: &DurableState,
    request: &AppendRequest,
) -> Result<(), Vec<DurabilityIssue>> {
    let mut issues = state_issues(profile, state);
    validate_request_scope(
        state,
        RequestScope {
            adapter_id: &request.adapter_id,
            namespace_id: &request.namespace_id,
            generation: request.generation,
        },
        &mut issues,
    );
    validate_level(profile, &state.descriptor.atomicity_domain, request.durability, &mut issues);
    validate_payload(profile, state, &request.value, &request.value_ref, &mut issues);
    let expected_sequence = state.next_log_sequence().unwrap_or_else(|issue| {
        issues.push(issue);
        request.expected_sequence
    });
    if request.expected_sequence != expected_sequence {
        issues.push(DurabilityIssue::SequenceMismatch {
            expected: expected_sequence,
            actual: request.expected_sequence,
        });
    }
    let current_records = state.buffered_log.len().saturating_add(state.durable_log.len());
    let actual_records = length_u64(current_records).saturating_add(SINGLE_AFFECTED_ITEM);
    if actual_records > profile.max_log_records {
        issues.push(DurabilityIssue::OperationLimitExceeded {
            actual: actual_records,
            maximum: profile.max_log_records,
        });
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert_eq!(request.expected_sequence, expected_sequence);
    debug_assert!(actual_records <= profile.max_log_records);
    Ok(())
}

// r[impl molten.fabric_durability.durable_log]
pub fn append_log(
    profile: &DurableStateProfile,
    state: &DurableState,
    request: &AppendRequest,
) -> Result<DurableTransition, Vec<DurabilityIssue>> {
    validate_append_log(profile, state, request)?;

    let value_bytes = u64::try_from(request.value.len()).map_err(|_| vec![DurabilityIssue::CollectionLimitExceeded])?;
    let mut next = state.clone();
    let record = LogRecord {
        sequence: request.expected_sequence,
        value: request.value.clone(),
        value_ref: request.value_ref.clone(),
        durability: request.durability,
    };
    next.buffered_log.push(record);
    next.buffered_bytes = checked_add_bytes(ByteSum {
        current: next.buffered_bytes,
        delta: value_bytes,
    })?;
    let outcome = if request.durability.is_durable() {
        for buffered in &mut next.buffered_log {
            buffered.durability = request.durability;
        }
        next.durable_log.append(&mut next.buffered_log);
        next.durable_bytes = checked_add_bytes(ByteSum {
            current: next.durable_bytes,
            delta: next.buffered_bytes,
        })?;
        next.buffered_bytes = 0;
        MutationOutcome::Durable
    } else {
        MutationOutcome::Buffered
    };
    ensure_quota(&next)?;
    debug_assert!(next.buffered_bytes.saturating_add(next.durable_bytes) <= next.descriptor.quota_bytes);
    debug_assert!(!request.durability.is_durable() || next.buffered_log.is_empty());
    Ok(DurableTransition {
        next,
        outcome,
        operation: "append-log".to_string(),
        affected_items: SINGLE_AFFECTED_ITEM,
        affected_bytes: value_bytes,
        retry_safe: false,
        reconciliation_required: false,
    })
}

// r[impl molten.fabric_durability.durable_log]
pub fn flush_log(
    profile: &DurableStateProfile,
    state: &DurableState,
    generation: u64,
    durability: DurabilityLevel,
) -> Result<DurableTransition, Vec<DurabilityIssue>> {
    let mut issues = state_issues(profile, state);
    validate_generation(state, generation, &mut issues);
    validate_level(profile, &state.descriptor.atomicity_domain, durability, &mut issues);
    if !durability.is_durable() {
        issues.push(DurabilityIssue::UnsupportedDurability(durability));
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut next = state.clone();
    let affected_items =
        u64::try_from(next.buffered_log.len()).map_err(|_| vec![DurabilityIssue::CollectionLimitExceeded])?;
    let affected_bytes = next.buffered_bytes;
    for record in &mut next.buffered_log {
        record.durability = durability;
    }
    next.durable_log.append(&mut next.buffered_log);
    next.durable_bytes = checked_add_bytes(ByteSum {
        current: next.durable_bytes,
        delta: affected_bytes,
    })?;
    next.buffered_bytes = 0;
    debug_assert!(next.buffered_log.is_empty());
    debug_assert_eq!(next.buffered_bytes, 0);
    Ok(DurableTransition {
        next,
        outcome: MutationOutcome::Durable,
        operation: "flush-log".to_string(),
        affected_items,
        affected_bytes,
        retry_safe: true,
        reconciliation_required: false,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogTruncationInput<'a> {
    pub generation: u64,
    pub retain_from_sequence: u64,
    pub authority_ref: Option<&'a str>,
}

// r[impl molten.fabric_durability.durable_log]
pub fn truncate_log(
    profile: &DurableStateProfile,
    state: &DurableState,
    input: LogTruncationInput<'_>,
) -> Result<DurableTransition, Vec<DurabilityIssue>> {
    let LogTruncationInput {
        generation,
        retain_from_sequence,
        authority_ref,
    } = input;
    let mut issues = state_issues(profile, state);
    validate_generation(state, generation, &mut issues);
    if state.descriptor.retention_authority_ref.as_deref() != authority_ref {
        issues.push(DurabilityIssue::RetentionAuthorityRequired);
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut next = state.clone();
    let before = next.durable_log.len();
    let removed_bytes = next.durable_log.iter().filter(|record| record.sequence < retain_from_sequence).try_fold(
        0u64,
        |total, record| {
            let bytes =
                u64::try_from(record.value.len()).map_err(|_| vec![DurabilityIssue::CollectionLimitExceeded])?;
            checked_add_bytes(ByteSum {
                current: total,
                delta: bytes,
            })
        },
    )?;
    next.durable_log.retain(|record| record.sequence >= retain_from_sequence);
    next.durable_bytes = next.durable_bytes.checked_sub(removed_bytes).ok_or_else(|| {
        vec![DurabilityIssue::ByteLimitExceeded {
            actual: removed_bytes,
            maximum: state.durable_bytes,
        }]
    })?;
    let affected_items = u64::try_from(before.saturating_sub(next.durable_log.len()))
        .map_err(|_| vec![DurabilityIssue::CollectionLimitExceeded])?;
    debug_assert!(next.durable_log.iter().all(|record| record.sequence >= retain_from_sequence));
    debug_assert!(next.durable_log.len() <= before);
    Ok(DurableTransition {
        next,
        outcome: MutationOutcome::Durable,
        operation: "truncate-log".to_string(),
        affected_items,
        affected_bytes: removed_bytes,
        retry_safe: true,
        reconciliation_required: false,
    })
}

// r[impl molten.fabric_durability.durable_log]
pub fn read_log(state: &DurableState, sequence: u64) -> Option<&LogRecord> {
    state.durable_log.iter().chain(state.buffered_log.iter()).find(|record| record.sequence == sequence)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogScanRequest {
    pub start_sequence: u64,
    pub max_records: u64,
}

// r[impl molten.fabric_durability.durable_log]
pub fn scan_log(state: &DurableState, request: LogScanRequest) -> Result<LogScanPage, DurabilityIssue> {
    let LogScanRequest {
        start_sequence,
        max_records,
    } = request;
    if max_records == 0 {
        return Err(DurabilityIssue::ZeroLimit("log-scan-limit"));
    }
    let max_records = usize::try_from(max_records).map_err(|_| DurabilityIssue::CollectionLimitExceeded)?;
    // The page never holds more records than the log does.
    let held = state.durable_log.len().saturating_add(state.buffered_log.len());
    let mut records = Vec::with_capacity(max_records.min(held));
    let mut continuation = None;
    for record in state
        .durable_log
        .iter()
        .chain(state.buffered_log.iter())
        .filter(|record| record.sequence >= start_sequence)
    {
        if records.len() == max_records {
            continuation = Some(record.sequence);
            break;
        }
        records.push(record.clone());
    }
    debug_assert!(records.len() <= max_records);
    debug_assert!(continuation.is_none() || records.len() == max_records);
    Ok(LogScanPage { records, continuation })
}

pub fn log_tail(state: &DurableState) -> Option<&LogRecord> {
    state.buffered_log.last().or_else(|| state.durable_log.last())
}
