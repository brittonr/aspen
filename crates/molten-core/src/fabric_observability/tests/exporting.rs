use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Clone, Copy)]
struct ProfileFlags {
    is_required: bool,
    should_drop_on_backpressure: bool,
}

fn adapter_profile(flags: ProfileFlags) -> ObservationAdapterProfile {
    ObservationAdapterProfile {
        schema: OBSERVATION_ADAPTER_PROFILE_SCHEMA.to_string(),
        adapter_id: "prometheus-export".to_string(),
        adapter_ref: test_ref("prometheus-adapter"),
        profile_ref: profile().profile_ref,
        class: ObservationAdapterClass::Prometheus,
        max_queued_bytes: MAX_QUEUED_BYTES,
        timeout_ticks: ADAPTER_TIMEOUT_TICKS,
        drop_on_backpressure: flags.should_drop_on_backpressure,
        required: flags.is_required,
        evidence_refs: vec![test_ref("adapter-evidence")],
        non_claims: REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
    }
}

fn delivery_request() -> AdapterDeliveryRequest {
    AdapterDeliveryRequest {
        operation_ref: test_ref("export-operation"),
        adapter_ref: test_ref("prometheus-adapter"),
        payload_ref: test_ref("snapshot-payload"),
        payload_bytes: PAYLOAD_BYTES,
        submitted_tick: OBSERVED_TICK,
        deadline_tick: OBSERVED_TICK + ADAPTER_TIMEOUT_TICKS,
    }
}

fn runtime_observation() -> AdapterRuntimeObservation {
    AdapterRuntimeObservation {
        available: true,
        queued_bytes: 0,
        completed_tick: OBSERVED_TICK,
        dropped_observations: 0,
        cancelled: false,
        failure: None,
    }
}

// r[verify molten.fabric_observability.failure_semantics]
// r[verify molten.fabric_observability.adapter_contract]
#[test]
fn adapter_terminal_failures_are_explicit_bounded_and_policy_visible() {
    let profile = profile();
    let adapter = adapter_profile(ProfileFlags {
        is_required: true,
        should_drop_on_backpressure: false,
    });
    let request = delivery_request();
    let exported = evaluate_adapter_delivery(&profile, &adapter, &request, &runtime_observation(), None);
    assert_eq!(exported.kind, AdapterOutcomeKind::Exported);
    assert!(!exported.service_policy_signal);

    let mut exact_bound_runtime = runtime_observation();
    exact_bound_runtime.queued_bytes = QUEUED_AT_LIMIT;
    let exact_bound = evaluate_adapter_delivery(&profile, &adapter, &request, &exact_bound_runtime, None);
    assert_eq!(exact_bound.kind, AdapterOutcomeKind::Exported);

    let mut unavailable_runtime = runtime_observation();
    unavailable_runtime.available = false;
    let unavailable = evaluate_adapter_delivery(&profile, &adapter, &request, &unavailable_runtime, None);
    assert_eq!(unavailable.kind, AdapterOutcomeKind::Unavailable);
    assert!(unavailable.service_policy_signal);

    let mut pressure_runtime = runtime_observation();
    pressure_runtime.queued_bytes = QUEUED_NEAR_LIMIT;
    let pressure = evaluate_adapter_delivery(&profile, &adapter, &request, &pressure_runtime, None);
    assert_eq!(pressure.kind, AdapterOutcomeKind::Backpressure);

    let dropping_adapter = adapter_profile(ProfileFlags {
        is_required: false,
        should_drop_on_backpressure: true,
    });
    let dropped = evaluate_adapter_delivery(&profile, &dropping_adapter, &request, &pressure_runtime, None);
    assert_eq!(dropped.kind, AdapterOutcomeKind::Dropped);
    assert!(!dropped.service_policy_signal);

    let mut timeout_runtime = runtime_observation();
    timeout_runtime.completed_tick = request.deadline_tick + 1;
    let timeout = evaluate_adapter_delivery(&profile, &adapter, &request, &timeout_runtime, None);
    assert_eq!(timeout.kind, AdapterOutcomeKind::Timeout);

    let mut cancelled_runtime = runtime_observation();
    cancelled_runtime.cancelled = true;
    let cancelled = evaluate_adapter_delivery(&profile, &adapter, &request, &cancelled_runtime, None);
    assert_eq!(cancelled.kind, AdapterOutcomeKind::Cancelled);

    let stale = evaluate_adapter_delivery(&profile, &adapter, &request, &runtime_observation(), Some(OBSERVED_TICK));
    assert_eq!(stale.kind, AdapterOutcomeKind::Stale);

    for (failure, expected) in [
        (AdapterFailureClass::PermissionDenied, AdapterOutcomeKind::PermissionDenied),
        (AdapterFailureClass::UnsupportedCapability, AdapterOutcomeKind::Unsupported),
        (AdapterFailureClass::CorruptInput, AdapterOutcomeKind::Corrupt),
        (AdapterFailureClass::AdapterFailure, AdapterOutcomeKind::Failed),
    ] {
        let mut failed_runtime = runtime_observation();
        failed_runtime.failure = Some(failure);
        let failed = evaluate_adapter_delivery(&profile, &adapter, &request, &failed_runtime, None);
        assert_eq!(failed.kind, expected);
    }

    let mut dropped_runtime = runtime_observation();
    dropped_runtime.dropped_observations = 1;
    let dropped = evaluate_adapter_delivery(&profile, &adapter, &request, &dropped_runtime, None);
    assert_eq!(dropped.kind, AdapterOutcomeKind::Dropped);
}

// r[verify molten.fabric_observability.model]
// r[verify molten.fabric_observability.bounds_redaction]
#[test]
fn event_and_snapshot_validation_rejects_stale_or_secret_views() {
    let profile = profile();
    let event = ObservationEvent {
        schema: OBSERVATION_EVENT_SCHEMA.to_string(),
        event_ref: test_ref("event"),
        event_kind: "extension-transition".to_string(),
        severity: EventSeverity::Info,
        context: context("extension-a", ClaimScope::SystemExtension),
        detail: "bounded-transition".to_string(),
        attributes: vec![MetricLabel {
            name: "path".to_string(),
            value: "/private/state/root".to_string(),
            class: LabelClass::PrivatePath,
        }],
    };
    let sanitized = validate_event(&profile, &event, OBSERVED_TICK).expect("redacted event");
    assert_eq!(sanitized.attributes[0].value, "redacted");

    let mut secret_event = event;
    secret_event.detail = "secret:raw-event-payload".to_string();
    assert!(validate_event(&profile, &secret_event, OBSERVED_TICK).is_err());

    let snapshot = ObservationSnapshot {
        schema: OBSERVATION_SNAPSHOT_SCHEMA.to_string(),
        snapshot_id: "extension-snapshot".to_string(),
        profile_ref: profile.profile_ref.clone(),
        scope: ClaimScope::SystemExtension,
        generation: GENERATION_ONE,
        as_of_tick: OBSERVED_TICK,
        valid_until_tick: FRESH_UNTIL_TICK,
        series: Vec::new(),
        event_refs: vec![test_ref("event")],
        health_refs: vec![test_ref("health")],
        integrity_result_refs: Vec::new(),
        adapter_outcome_refs: Vec::new(),
        evidence_refs: vec![test_ref("snapshot-evidence")],
        non_claims: REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
    };
    assert!(validate_snapshot(&profile, &snapshot, OBSERVED_TICK).is_empty());
    let issues = validate_snapshot(&profile, &snapshot, STALE_TICK);
    assert!(issues.contains(&ObservabilityIssue::ObservationStale("extension-snapshot".to_string())));

    let mut next_snapshot = snapshot.clone();
    next_snapshot.snapshot_id = "extension-snapshot-next".to_string();
    next_snapshot.as_of_tick = OBSERVED_TICK + 1;
    let issues = validate_snapshot_batch(&profile, &[snapshot, next_snapshot], OBSERVED_TICK);
    assert!(issues.contains(&ObservabilityIssue::ExportFrequencyExceeded));
}

// r[verify molten.fabric_observability.failure_semantics]
#[test]
fn adapter_outcome_issues_keep_validation_then_classification_order() {
    let profile = profile();
    let mut pressure_runtime = runtime_observation();
    pressure_runtime.queued_bytes = QUEUED_NEAR_LIMIT;
    let dropped = evaluate_adapter_delivery(
        &profile,
        &adapter_profile(ProfileFlags {
            is_required: false,
            should_drop_on_backpressure: true,
        }),
        &delivery_request(),
        &pressure_runtime,
        None,
    );
    assert_eq!(dropped.kind, AdapterOutcomeKind::Dropped);
    assert_eq!(dropped.issues, vec![
        ObservabilityIssue::QueueBoundExceeded,
        ObservabilityIssue::ObservationDropped
    ]);

    let mut malformed = delivery_request();
    malformed.operation_ref = "not-a-ref".to_string();
    let mut unavailable_runtime = runtime_observation();
    unavailable_runtime.available = false;
    let unavailable = evaluate_adapter_delivery(
        &profile,
        &adapter_profile(ProfileFlags {
            is_required: true,
            should_drop_on_backpressure: false,
        }),
        &malformed,
        &unavailable_runtime,
        None,
    );
    assert_eq!(unavailable.kind, AdapterOutcomeKind::Unavailable);
    assert_eq!(unavailable.issues, vec![
        ObservabilityIssue::MalformedRef("adapter-operation-ref"),
        ObservabilityIssue::ExporterUnavailable
    ]);

    let failed = evaluate_adapter_delivery(
        &profile,
        &adapter_profile(ProfileFlags {
            is_required: true,
            should_drop_on_backpressure: false,
        }),
        &malformed,
        &runtime_observation(),
        None,
    );
    assert_eq!(failed.kind, AdapterOutcomeKind::Failed);
    assert_eq!(failed.issues, vec![ObservabilityIssue::MalformedRef("adapter-operation-ref")]);

    let mut timeout_runtime = runtime_observation();
    timeout_runtime.completed_tick = OBSERVED_TICK + ADAPTER_TIMEOUT_TICKS + 1;
    timeout_runtime.failure = Some(AdapterFailureClass::PermissionDenied);
    let denied = evaluate_adapter_delivery(
        &profile,
        &adapter_profile(ProfileFlags {
            is_required: true,
            should_drop_on_backpressure: false,
        }),
        &malformed,
        &timeout_runtime,
        None,
    );
    assert_eq!(denied.kind, AdapterOutcomeKind::PermissionDenied);
    assert_eq!(denied.issues, vec![
        ObservabilityIssue::MalformedRef("adapter-operation-ref"),
        ObservabilityIssue::PermissionDenied
    ]);
}
