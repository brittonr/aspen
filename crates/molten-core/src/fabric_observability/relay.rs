use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.fabric_observability.failure_semantics]
pub fn evaluate_adapter_delivery(
    observation_profile: &ObservationProfile,
    adapter: &ObservationAdapterProfile,
    request: &AdapterDeliveryRequest,
    runtime: &AdapterRuntimeObservation,
    last_export_tick: Option<u64>,
) -> AdapterOutcome {
    let mut issues = validate_adapter_profile(observation_profile, adapter);
    validate_dispatch_request(observation_profile, adapter, request, last_export_tick, &mut issues);
    let (kind, outcome_issues) = adapter_outcome_kind(adapter, request, runtime, &issues);
    issues.extend(outcome_issues);
    AdapterOutcome {
        operation_ref: request.operation_ref.clone(),
        adapter_ref: adapter.adapter_ref.clone(),
        payload_ref: request.payload_ref.clone(),
        kind,
        dropped_observations: runtime.dropped_observations,
        service_policy_signal: adapter.required && kind != AdapterOutcomeKind::Exported,
        issues,
    }
}

pub fn validate_adapter_outcome(
    profile: &ObservationProfile,
    adapter: &ObservationAdapterProfile,
    outcome: &AdapterOutcome,
) -> Vec<ObservabilityIssue> {
    let mut issues = validate_adapter_profile(profile, adapter);
    for (field, reference) in [
        ("adapter-outcome-operation-ref", outcome.operation_ref.as_str()),
        ("adapter-outcome-adapter-ref", outcome.adapter_ref.as_str()),
        ("adapter-outcome-payload-ref", outcome.payload_ref.as_str()),
    ] {
        if !crate::fabric::valid_blake3_ref(reference) {
            issues.push(ObservabilityIssue::MalformedRef(field));
        }
    }
    if outcome.adapter_ref != adapter.adapter_ref {
        issues.push(ObservabilityIssue::AdapterMismatch);
    }
    if outcome.issues.len() > profile.bounds.max_diagnostics {
        issues.push(ObservabilityIssue::CollectionLimitExceeded("adapter-outcome-issues"));
    }
    issues
}

pub fn validate_adapter_status(
    profile: &ObservationProfile,
    adapter: &ObservationAdapterProfile,
    status: &ObservationAdapterStatus,
) -> Vec<ObservabilityIssue> {
    let mut issues = validate_adapter_profile(profile, adapter);
    if status.schema != OBSERVATION_ADAPTER_STATUS_SCHEMA {
        issues.push(ObservabilityIssue::SchemaMismatch("adapter-status-schema"));
    }
    if status.adapter_ref != adapter.adapter_ref || status.class != adapter.class {
        issues.push(ObservabilityIssue::AdapterMismatch);
    }
    if !crate::fabric::valid_blake3_ref(&status.adapter_ref) {
        issues.push(ObservabilityIssue::MalformedRef("adapter-status-ref"));
    }
    if status.queued_bytes > adapter.max_queued_bytes {
        issues.push(ObservabilityIssue::QueueBoundExceeded);
    }
    if status.evidence_refs.iter().any(|reference| !crate::fabric::valid_blake3_ref(reference)) {
        issues.push(ObservabilityIssue::MalformedRef("adapter-status-evidence-ref"));
    }
    if status.issues.len() > profile.bounds.max_diagnostics {
        issues.push(ObservabilityIssue::CollectionLimitExceeded("adapter-status-issues"));
    }
    debug_assert!(!issues.is_empty() || status.adapter_ref == adapter.adapter_ref);
    debug_assert!(!issues.is_empty() || status.queued_bytes <= adapter.max_queued_bytes);
    issues
}

pub fn adapter_status_from_outcome(
    adapter: &ObservationAdapterProfile,
    outcome: &AdapterOutcome,
    runtime: &AdapterRuntimeObservation,
) -> ObservationAdapterStatus {
    ObservationAdapterStatus {
        schema: OBSERVATION_ADAPTER_STATUS_SCHEMA.to_string(),
        adapter_ref: adapter.adapter_ref.clone(),
        class: adapter.class,
        kind: outcome.kind,
        observed_tick: runtime.completed_tick,
        queued_bytes: runtime.queued_bytes,
        dropped_observations: runtime.dropped_observations,
        evidence_refs: adapter.evidence_refs.clone(),
        issues: outcome.issues.clone(),
    }
}

fn validate_dispatch_request(
    observation_profile: &ObservationProfile,
    adapter: &ObservationAdapterProfile,
    request: &AdapterDeliveryRequest,
    last_export_tick: Option<u64>,
    issues: &mut Vec<ObservabilityIssue>,
) {
    let before = issues.len();
    for (field, reference) in [
        ("adapter-operation-ref", request.operation_ref.as_str()),
        ("adapter-request-adapter-ref", request.adapter_ref.as_str()),
        ("adapter-payload-ref", request.payload_ref.as_str()),
    ] {
        if !crate::fabric::valid_blake3_ref(reference) {
            issues.push(ObservabilityIssue::MalformedRef(field));
        }
    }
    if request.adapter_ref != adapter.adapter_ref {
        issues.push(ObservabilityIssue::AdapterMismatch);
    }
    if request.payload_bytes == 0 {
        issues.push(ObservabilityIssue::ZeroBound("adapter-payload-bytes"));
    }
    if request.payload_bytes > adapter.max_queued_bytes
        || request.payload_bytes > observation_profile.bounds.max_queued_bytes
    {
        issues.push(ObservabilityIssue::QueueBoundExceeded);
    }
    if request.deadline_tick < request.submitted_tick {
        issues.push(ObservabilityIssue::DeadlineExceeded);
    }
    match request.submitted_tick.checked_add(adapter.expiry_ticks) {
        Some(maximum_deadline) if request.deadline_tick > maximum_deadline => {
            issues.push(ObservabilityIssue::DeadlineExceeded);
        }
        Some(_) => {}
        None => issues.push(ObservabilityIssue::ArithmeticOverflow),
    }
    if let Some(last_tick) = last_export_tick {
        match last_tick.checked_add(observation_profile.bounds.min_export_cadence_ticks) {
            Some(next_tick) if request.submitted_tick < next_tick => {
                issues.push(ObservabilityIssue::ExportFrequencyExceeded);
            }
            Some(_) => {}
            None => issues.push(ObservabilityIssue::ArithmeticOverflow),
        }
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || request.adapter_ref == adapter.adapter_ref);
}

/// Classifies the delivery against the issues found so far and returns the issues the
/// classification adds, in the order the caller appends them.
fn adapter_outcome_kind(
    adapter: &ObservationAdapterProfile,
    request: &AdapterDeliveryRequest,
    runtime: &AdapterRuntimeObservation,
    prior_issues: &[ObservabilityIssue],
) -> (AdapterOutcomeKind, Vec<ObservabilityIssue>) {
    if let Some(failure) = runtime.failure {
        let (kind, issue) = failure_outcome(failure);
        return (kind, vec![issue]);
    }
    if runtime.cancelled {
        return (AdapterOutcomeKind::Cancelled, vec![ObservabilityIssue::Cancelled]);
    }
    if !runtime.available {
        return (AdapterOutcomeKind::Unavailable, vec![ObservabilityIssue::ExporterUnavailable]);
    }
    if prior_issues.iter().any(|issue| {
        matches!(
            issue,
            ObservabilityIssue::AdapterMismatch
                | ObservabilityIssue::MalformedRef(_)
                | ObservabilityIssue::ZeroBound(_)
                | ObservabilityIssue::ArithmeticOverflow
        )
    }) {
        return (AdapterOutcomeKind::Failed, Vec::new());
    }
    if prior_issues.contains(&ObservabilityIssue::ExportFrequencyExceeded) {
        return (AdapterOutcomeKind::Stale, Vec::new());
    }
    if runtime.completed_tick > request.deadline_tick {
        return (AdapterOutcomeKind::Timeout, vec![ObservabilityIssue::DeadlineExceeded]);
    }
    match runtime.queued_bytes.checked_add(request.payload_bytes) {
        Some(total) if total > adapter.max_queued_bytes => {
            if adapter.drop_on_backpressure {
                return (AdapterOutcomeKind::Dropped, vec![
                    ObservabilityIssue::QueueBoundExceeded,
                    ObservabilityIssue::ObservationDropped,
                ]);
            }
            return (AdapterOutcomeKind::Backpressure, vec![ObservabilityIssue::QueueBoundExceeded]);
        }
        Some(_) => {}
        None => return (AdapterOutcomeKind::Failed, vec![ObservabilityIssue::ArithmeticOverflow]),
    }
    debug_assert!(runtime.available && !runtime.cancelled);
    debug_assert!(runtime.completed_tick <= request.deadline_tick);
    if runtime.dropped_observations > 0 {
        (AdapterOutcomeKind::Dropped, vec![ObservabilityIssue::ObservationDropped])
    } else if prior_issues.contains(&ObservabilityIssue::QueueBoundExceeded)
        || prior_issues.contains(&ObservabilityIssue::DeadlineExceeded)
    {
        (AdapterOutcomeKind::Failed, Vec::new())
    } else {
        (AdapterOutcomeKind::Exported, Vec::new())
    }
}

fn failure_outcome(failure: AdapterFailureClass) -> (AdapterOutcomeKind, ObservabilityIssue) {
    match failure {
        AdapterFailureClass::PermissionDenied => {
            (AdapterOutcomeKind::PermissionDenied, ObservabilityIssue::PermissionDenied)
        }
        AdapterFailureClass::UnsupportedCapability => {
            (AdapterOutcomeKind::Unsupported, ObservabilityIssue::UnsupportedCapability)
        }
        AdapterFailureClass::CorruptInput => (AdapterOutcomeKind::Corrupt, ObservabilityIssue::CorruptInput),
        AdapterFailureClass::AdapterFailure => (AdapterOutcomeKind::Failed, ObservabilityIssue::AdapterFailure),
    }
}
