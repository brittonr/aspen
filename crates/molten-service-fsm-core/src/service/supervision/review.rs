//! The supervision report and gate: the report record, reader, replay and summary, and the gate
//! checks over a report with their receipt.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::codec::*;
use super::episode::*;
use super::types::*;
use crate::error::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::service_records::*;

/// The canonical `<service-supervision-report-v1 ...>` record binding `input`.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn service_supervision_report_value(input: ReportValueInput<'_>) -> Result<PackedValue> {
    validate_report_input(&input)?;
    Ok(record("service-supervision-report-v1", vec![
        string(SERVICE_SUPERVISION_REPORT_SCHEMA),
        record("suite", vec![input.suite_value.clone()]),
        values_field("failures", input.failure_markers),
        values_field("statuses", input.statuses),
        values_field("lifecycle", input.lifecycle_receipts),
        values_field("monitor-notifications", input.monitor_notifications),
        values_field("restart-decisions", input.restart_decisions),
        values_field("scheduled-demands", input.scheduled_demands),
        values_field("cleanup", input.cleanup_receipts),
        values_field("retractions", input.retractions),
        values_field("retention", input.retention_inputs),
        passing_checks(&[
            "canonical-service-supervision-report",
            "monitor-order-bound",
            "cleanup-retention-bound",
        ]),
    ]))
}

/// Reads a `<service-supervision-report-v1 ...>` record into the run it reports.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn parse_service_supervision_report(value: &PackedValue) -> Result<ServiceSupervisionRun> {
    let fields =
        record_fields(value, "service-supervision-report-v1", 12, "expected <service-supervision-report-v1 ...>")?;
    require_schema(&fields[0], SERVICE_SUPERVISION_REPORT_SCHEMA, "service supervision report schema")?;
    let checks = parse_checks(&fields[11])?;
    require_check(&checks, "canonical-service-supervision-report", "service supervision report")?;
    let suite_value = record_value(&fields[1], "suite")?;
    Ok(ServiceSupervisionRun {
        suite_ref: canonical_hash(&suite_value),
        suite_value,
        report_ref: canonical_hash(value),
        failure_markers: parse_value_sequence(&fields[2], "failures")?,
        statuses: parse_value_sequence(&fields[3], "statuses")?,
        lifecycle_receipts: parse_value_sequence(&fields[4], "lifecycle")?,
        monitor_notifications: parse_value_sequence(&fields[5], "monitor-notifications")?,
        restart_decisions: parse_value_sequence(&fields[6], "restart-decisions")?,
        scheduled_demands: parse_value_sequence(&fields[7], "scheduled-demands")?,
        cleanup_receipts: parse_value_sequence(&fields[8], "cleanup")?,
        retractions: parse_value_sequence(&fields[9], "retractions")?,
        retention_inputs: parse_value_sequence(&fields[10], "retention")?,
        value: value.clone(),
    })
}

/// Re-runs the report's suite and denies unless the rerun's report identity matches.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn replay_service_supervision_report(value: &PackedValue) -> Result<ServiceSupervisionReplay> {
    let report = parse_service_supervision_report(value)?;
    let rerun = run_service_supervision_suite_value(&report.suite_value)?;
    let expected_report_ref = canonical_hash(value);
    if expected_report_ref != rerun.report_ref {
        return Err(denied(format!(
            "service supervision replay divergence: expected {expected_report_ref}, got {}",
            rerun.report_ref
        )));
    }
    Ok(ServiceSupervisionReplay {
        expected_report_ref,
        actual_report_ref: rerun.report_ref,
        decision: "pass".to_string(),
    })
}

/// `service supervision report ref=... suite=... monitors=N restart=... cleanup=N retractions=N`.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn service_supervision_summary(value: &PackedValue) -> Result<String> {
    let report = parse_service_supervision_report(value)?;
    let restart_decision = first_restart_decision(&report)?.unwrap_or_else(|| "none".to_string());
    Ok(format!(
        "service supervision report ref={} suite={} monitors={} restart={} cleanup={} retractions={}",
        report.report_ref,
        report.suite_ref,
        report.monitor_notifications.len(),
        restart_decision,
        report.cleanup_receipts.len(),
        report.retractions.len()
    ))
}

/// The decision of the report's first restart decision record, if any.
pub(super) fn first_restart_decision(report: &ServiceSupervisionRun) -> Result<Option<String>> {
    report
        .restart_decisions
        .first()
        .map(parse_service_restart_decision)
        .transpose()
        .map(|decision| decision.map(|decision| decision.decision))
}

fn validate_report_input(input: &ReportValueInput<'_>) -> Result<()> {
    ensure_count_at_most(input.failure_markers.len(), "service supervision failures")?;
    ensure_count_at_most(input.statuses.len(), "service supervision statuses")?;
    ensure_count_at_most(input.lifecycle_receipts.len(), "service supervision lifecycle receipts")?;
    ensure_count_at_most(input.monitor_notifications.len(), "service monitor notifications")?;
    ensure_count_at_most(input.restart_decisions.len(), "service restart decisions")?;
    ensure_count_at_most(input.scheduled_demands.len(), "service scheduled demands")?;
    ensure_count_at_most(input.cleanup_receipts.len(), "service cleanup receipts")?;
    ensure_count_at_most(input.retractions.len(), "service retractions")?;
    ensure_count_at_most(input.retention_inputs.len(), "service retention inputs")
}

/// Gates a report: `pass` when it replays and carries every required evidence record.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn gate_service_supervision_report(value: &PackedValue) -> Result<ServiceSupervisionGate> {
    let report = parse_service_supervision_report(value)?;
    let mut diagnostics = service_supervision_gate_diagnostics(&report)?;
    let restart_decision = first_restart_decision(&report)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let receipt_value = service_supervision_gate_receipt_value(&GateReceiptValueInput {
        decision,
        report_ref: &report.report_ref,
        suite_ref: &report.suite_ref,
        restart_decision: restart_decision.as_deref(),
        status_count: report.statuses.len(),
        monitor_count: report.monitor_notifications.len(),
        cleanup_count: report.cleanup_receipts.len(),
        diagnostics: &diagnostics,
    })?;
    diagnostics.shrink_to_fit();
    Ok(ServiceSupervisionGate {
        receipt_ref: canonical_hash(&receipt_value),
        report_ref: report.report_ref,
        suite_ref: report.suite_ref,
        decision: decision.to_string(),
        restart_decision,
        status_count: report.statuses.len(),
        monitor_count: report.monitor_notifications.len(),
        cleanup_count: report.cleanup_receipts.len(),
        diagnostics,
        value: receipt_value,
    })
}

/// Reads a `<service-supervision-gate-receipt-v1 ...>` record.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn parse_service_supervision_gate_receipt(value: &PackedValue) -> Result<ServiceSupervisionGateReceipt> {
    let fields = record_fields(
        value,
        "service-supervision-gate-receipt-v1",
        10,
        "expected <service-supervision-gate-receipt-v1 ...>",
    )?;
    require_schema(&fields[0], SERVICE_SUPERVISION_GATE_RECEIPT_SCHEMA, "service supervision gate receipt schema")?;
    let checks = parse_checks(&fields[9])?;
    require_check(&checks, "service-supervision-gate-is-not-authority", "service supervision gate receipt")?;
    let decision = record_string(&fields[1], "decision")?;
    validate_decision(&decision, "service supervision gate decision")?;
    let restart_decision = record_optional_string(&fields[4], "restart-decision")?;
    if let Some(decision) = &restart_decision {
        validate_restart_decision(decision, "service supervision restart decision")?;
    }
    Ok(ServiceSupervisionGateReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        report_ref: record_ref(&fields[2], "report")?,
        suite_ref: record_ref(&fields[3], "suite")?,
        restart_decision,
        status_count: record_u64(&fields[5], "status-count")?,
        monitor_count: record_u64(&fields[6], "monitor-count")?,
        cleanup_count: record_u64(&fields[7], "cleanup-count")?,
        diagnostics: parse_string_sequence(&fields[8], "diagnostics")?,
    })
}

/// The gate's denial diagnostics; a malformed evidence record denies the gate call itself.
fn service_supervision_gate_diagnostics(report: &ServiceSupervisionRun) -> Result<Vec<String>> {
    let mut diagnostics = Vec::with_capacity(8);
    if let Err(error) = replay_service_supervision_report(&report.value) {
        diagnostics.push(format!("service supervision gate replay failed: {}", error.shell_display()));
    }
    let required = [
        (report.failure_markers.is_empty(), "service supervision gate requires a failure marker"),
        (report.statuses.is_empty(), "service supervision gate requires status evidence"),
        (report.lifecycle_receipts.is_empty(), "service supervision gate requires lifecycle receipt evidence"),
        (report.restart_decisions.is_empty(), "service supervision gate requires restart decision evidence"),
    ];
    diagnostics.extend(required.iter().filter(|(is_missing, _)| *is_missing).map(|(_, message)| message.to_string()));
    validate_evidence_records(report)?;
    Ok(diagnostics)
}

fn validate_evidence_records(report: &ServiceSupervisionRun) -> Result<()> {
    for value in &report.failure_markers {
        parse_failure_marker_ref(value)?;
    }
    for value in &report.statuses {
        parse_service_status(value)?;
    }
    for value in &report.lifecycle_receipts {
        parse_service_lifecycle_receipt(value)?;
    }
    for value in &report.restart_decisions {
        parse_service_restart_decision(value)?;
    }
    for value in &report.monitor_notifications {
        parse_monitor_notification_ref(value)?;
    }
    for value in &report.cleanup_receipts {
        parse_service_cleanup_receipt(value)?;
    }
    for value in &report.retractions {
        parse_retraction_ref(value)?;
    }
    Ok(())
}

fn service_supervision_gate_receipt_value(input: &GateReceiptValueInput<'_>) -> Result<PackedValue> {
    validate_decision(input.decision, "service supervision gate receipt decision")?;
    let gate_status = if input.decision == "pass" { "pass" } else { "fail" };
    Ok(record("service-supervision-gate-receipt-v1", vec![
        string(SERVICE_SUPERVISION_GATE_RECEIPT_SCHEMA),
        string_field("decision", input.decision),
        string_field("report", input.report_ref),
        string_field("suite", input.suite_ref),
        record("restart-decision", vec![optional_ref_value(input.restart_decision)]),
        u64_field("status-count", count_as_u64(input.status_count, "service status count")?),
        u64_field("monitor-count", count_as_u64(input.monitor_count, "service monitor count")?),
        u64_field("cleanup-count", count_as_u64(input.cleanup_count, "service cleanup count")?),
        refs_field("diagnostics", input.diagnostics),
        checks_value(&[
            ("supervision-report-replay", gate_status),
            ("failure-status-lifecycle-bound", gate_status),
            ("restart-decision-bound", gate_status),
            ("monitor-notifications-bound", gate_status),
            ("cleanup-evidence-bound", gate_status),
            ("service-supervision-gate-is-not-authority", "pass"),
        ]),
    ]))
}

/// The identity of a `<service-failure-v1 ...>` marker, denying a malformed one.
fn parse_failure_marker_ref(value: &PackedValue) -> Result<String> {
    let fields = record_fields(value, "service-failure-v1", 6, "expected <service-failure-v1 ...>")?;
    require_schema(&fields[0], SERVICE_FAILURE_MARKER_SCHEMA, "service failure marker schema")?;
    require_check(&parse_checks(&fields[5])?, "logical-supervision", "service failure marker")?;
    Ok(canonical_hash(value))
}

fn parse_monitor_notification_ref(value: &PackedValue) -> Result<String> {
    let fields =
        record_fields(value, "service-monitor-notification-v1", 7, "expected <service-monitor-notification-v1 ...>")?;
    require_schema(&fields[0], SERVICE_MONITOR_NOTIFICATION_SCHEMA, "service monitor notification schema")?;
    require_check(&parse_checks(&fields[6])?, "failure-bound", "service monitor notification")?;
    Ok(canonical_hash(value))
}

fn parse_retraction_ref(value: &PackedValue) -> Result<String> {
    let fields = record_fields(value, "service-retraction-v1", 8, "expected <service-retraction-v1 ...>")?;
    require_schema(&fields[0], SERVICE_RETRACTION_SCHEMA, "service retraction schema")?;
    require_check(&parse_checks(&fields[7])?, "service-owned-retraction", "service retraction")?;
    Ok(canonical_hash(value))
}
