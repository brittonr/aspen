//! The supervision report and gate: the report record, reader, replay and summary, and the gate
//! checks over a report with their receipt.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::codec::*;
use super::episode::*;
use super::types::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::*;

/// The canonical `<service-supervision-report-v1 ...>` record binding `input`.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn supervision_report_value(input: ReportValueInput<'_>) -> Result<PackedValue> {
    validate_report_input(&input)?;
    debug_assert!(input.statuses.len() <= MAX_SUPERVISION_ITEMS);
    debug_assert!(input.failure_markers.len() <= MAX_SUPERVISION_ITEMS);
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
pub fn parse_supervision_report(value: &PackedValue) -> Result<SupervisionRun> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = record_fields(value, ExpectedRecord {
        label: "service-supervision-report-v1",
        arity: 12,
        message: "expected <service-supervision-report-v1 ...>",
    })?;
    crate::wire::checked_schema(
        &fields[0],
        SERVICE_SUPERVISION_REPORT_SCHEMA,
        field("service supervision report schema"),
        KernelError::Supervision,
    )?;
    let checks = parse_checks(&fields[11])?;
    require_check(&checks, "canonical-service-supervision-report", field("service supervision report"))?;
    let suite_value = record_value(&fields[1], "suite")?;
    let suite_ref = canonical_hash(&suite_value);
    let report_ref = canonical_hash(value);
    debug_assert!(!suite_ref.is_empty());
    debug_assert!(!report_ref.is_empty());
    Ok(SupervisionRun {
        suite_ref,
        suite_value,
        report_ref,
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
pub fn replay_supervision_report(value: &PackedValue) -> Result<SupervisionReplay> {
    let report = parse_supervision_report(value)?;
    let rerun = run_supervision_suite_value(&report.suite_value)?;
    let expected_report_ref = canonical_hash(value);
    if expected_report_ref != rerun.report_ref {
        return Err(denied(format!(
            "service supervision replay divergence: expected {expected_report_ref}, got {}",
            rerun.report_ref
        )));
    }
    Ok(SupervisionReplay {
        expected_report_ref,
        actual_report_ref: rerun.report_ref,
        decision: "pass".to_string(),
    })
}

/// `service supervision report ref=... suite=... monitors=N restart=... cleanup=N retractions=N`.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn supervision_summary(value: &PackedValue) -> Result<String> {
    let report = parse_supervision_report(value)?;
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
pub(super) fn first_restart_decision(report: &SupervisionRun) -> Result<Option<String>> {
    report
        .restart_decisions
        .first()
        .map(parse_unit_restart_decision)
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
pub fn gate_supervision_report(value: &PackedValue) -> Result<SupervisionGate> {
    let report = parse_supervision_report(value)?;
    let mut diagnostics = supervision_gate_diagnostics(&report)?;
    let restart_decision = first_restart_decision(&report)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let receipt_value = supervision_gate_receipt_value(&GateReceiptValueInput {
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
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!report.report_ref.is_empty());
    Ok(SupervisionGate {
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
pub fn parse_supervision_gate_receipt(value: &PackedValue) -> Result<SupervisionGateReceipt> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = record_fields(value, ExpectedRecord {
        label: "service-supervision-gate-receipt-v1",
        arity: 10,
        message: "expected <service-supervision-gate-receipt-v1 ...>",
    })?;
    crate::wire::checked_schema(
        &fields[0],
        SERVICE_SUPERVISION_GATE_RECEIPT_SCHEMA,
        field("service supervision gate receipt schema"),
        KernelError::Supervision,
    )?;
    let checks = parse_checks(&fields[9])?;
    require_check(&checks, "service-supervision-gate-is-not-authority", field("service supervision gate receipt"))?;
    let decision = record_string(&fields[1], "decision")?;
    validate_decision(&decision, field("service supervision gate decision"))?;
    let report_ref = record_string(&fields[2], "report")?;
    require_ref(&report_ref, field("report"))?;
    let suite_ref = record_string(&fields[3], "suite")?;
    require_ref(&suite_ref, field("suite"))?;
    let restart_decision = record_optional_string(&fields[4], "restart-decision")?;
    if let Some(decision) = &restart_decision {
        validate_restart_decision(decision, field("service supervision restart decision"))?;
    }
    debug_assert!(!report_ref.is_empty());
    debug_assert!(!suite_ref.is_empty());
    Ok(SupervisionGateReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        report_ref,
        suite_ref,
        restart_decision,
        status_count: record_u64(&fields[5], "status-count")?,
        monitor_count: record_u64(&fields[6], "monitor-count")?,
        cleanup_count: record_u64(&fields[7], "cleanup-count")?,
        diagnostics: parse_string_sequence(&fields[8], "diagnostics")?,
    })
}

/// The gate's denial diagnostics; a malformed evidence record denies the gate call itself.
fn supervision_gate_diagnostics(report: &SupervisionRun) -> Result<Vec<String>> {
    let mut diagnostics = Vec::with_capacity(8);
    if let Err(error) = replay_supervision_report(&report.value) {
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

fn validate_evidence_records(report: &SupervisionRun) -> Result<()> {
    for value in &report.failure_markers {
        super::intake::parse_failure_marker_ref(value)?;
    }
    for value in &report.statuses {
        parse_unit_status(value)?;
    }
    for value in &report.lifecycle_receipts {
        parse_unit_lifecycle_receipt(value)?;
    }
    for value in &report.restart_decisions {
        parse_unit_restart_decision(value)?;
    }
    for value in &report.monitor_notifications {
        super::intake::parse_monitor_notification_ref(value)?;
    }
    for value in &report.cleanup_receipts {
        parse_unit_cleanup_receipt(value)?;
    }
    for value in &report.retractions {
        super::intake::parse_retraction_ref(value)?;
    }
    debug_assert!(!report.report_ref.is_empty());
    debug_assert!(!report.suite_ref.is_empty());
    Ok(())
}

fn supervision_gate_receipt_value(input: &GateReceiptValueInput<'_>) -> Result<PackedValue> {
    let field = molten_preserves_core::view::FieldLabel;
    validate_decision(input.decision, field("service supervision gate receipt decision"))?;
    let gate_status = if input.decision == "pass" { "pass" } else { "fail" };
    debug_assert!(matches!(gate_status, "pass" | "fail"));
    debug_assert!(!input.report_ref.is_empty());
    Ok(record("service-supervision-gate-receipt-v1", vec![
        string(SERVICE_SUPERVISION_GATE_RECEIPT_SCHEMA),
        string_field(field("decision"), input.decision),
        string_field(field("report"), input.report_ref),
        string_field(field("suite"), input.suite_ref),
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
