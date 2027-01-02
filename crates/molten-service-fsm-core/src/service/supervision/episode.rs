//! One logical supervision run: failure marker, statuses, monitor notifications and lifecycle.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::codec::*;
use super::intake::*;
use super::recovery::*;
use super::review::*;
use super::types::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::*;

/// Parses a suite value and runs it.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn run_supervision_suite_value(value: &PackedValue) -> Result<SupervisionRun> {
    let suite = parse_supervision_suite(value)?;
    run_supervision_suite(&suite)
}

/// The records one logical failure of the suite's service produces and the report binding them.
// r[impl molten.sam_service_supervision.spec.supervision]
// r[impl molten.sam_service_supervision_cleanup.spec.logical_supervision]
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn run_supervision_suite(suite: &SupervisionSuite) -> Result<SupervisionRun> {
    let monitors = ordered_monitors(suite)?;
    let failure_marker = failure_marker_value(suite);
    let failure_ref = canonical_hash(&failure_marker);
    let monitor_refs = monitors.iter().map(|monitor| monitor.monitor_ref.clone()).collect::<Vec<_>>();
    let failure_status = failure_status_value(suite, &failure_ref, &monitor_refs)?;
    let failure_status_ref = canonical_hash(&failure_status);
    let monitor_notifications = monitor_notification_values(&monitors, suite, MonitorNotificationRefs {
        failure_ref: &failure_ref,
        failure_status_ref: &failure_status_ref,
    });
    let notification_refs = monitor_notifications.iter().map(canonical_hash).collect::<Vec<_>>();
    let supervision_refs = supervision_refs(suite, &monitor_refs, &notification_refs)?;
    let failure_lifecycle = failure_lifecycle_receipt(suite, &failure_status_ref, &supervision_refs)?;
    let restart_evaluation = evaluate_restart(suite)?;
    let restart_decision = restart_decision_value(suite, &restart_evaluation, &canonical_hash(&failure_lifecycle))?;
    let restart_decision_ref = canonical_hash(&restart_decision);
    let scheduled_demands = scheduled_demands(suite, &restart_evaluation)?;
    let cleanup = evaluate_cleanup(suite, &restart_evaluation, &restart_decision_ref)?;
    let final_statuses = final_status_values(suite, FinalStatusInput {
        failure_ref: &failure_ref,
        restart: &restart_evaluation,
        restart_decision_ref: &restart_decision_ref,
        monitor_refs: &monitor_refs,
    })?;
    let statuses = status_values(failure_status, final_statuses)?;
    let mut run = SupervisionRun {
        suite_ref: suite.suite_ref.clone(),
        suite_value: suite.value.clone(),
        report_ref: String::new(),
        failure_markers: vec![failure_marker],
        statuses,
        lifecycle_receipts: vec![failure_lifecycle],
        monitor_notifications,
        restart_decisions: vec![restart_decision],
        scheduled_demands,
        cleanup_receipts: cleanup.cleanup_receipt.into_iter().collect(),
        retractions: cleanup.retractions,
        retention_inputs: cleanup.retention_input.into_iter().collect(),
        value: PackedValue::Sequence(Vec::new()),
    };
    run.value = supervision_report_value(report_input(&run))?;
    run.report_ref = canonical_hash(&run.value);
    debug_assert!(!run.report_ref.is_empty());
    debug_assert!(!run.statuses.is_empty());
    Ok(run)
}

/// The report sequences of `run`, bound to its suite.
pub(super) fn report_input(run: &SupervisionRun) -> ReportValueInput<'_> {
    ReportValueInput {
        suite_value: &run.suite_value,
        failure_markers: &run.failure_markers,
        statuses: &run.statuses,
        lifecycle_receipts: &run.lifecycle_receipts,
        monitor_notifications: &run.monitor_notifications,
        restart_decisions: &run.restart_decisions,
        scheduled_demands: &run.scheduled_demands,
        cleanup_receipts: &run.cleanup_receipts,
        retractions: &run.retractions,
        retention_inputs: &run.retention_inputs,
    }
}

/// The monitors of the suite's own service, ordered by service, monitor ref and observer.
fn ordered_monitors(suite: &SupervisionSuite) -> Result<Vec<UnitMonitor>> {
    let mut monitors = suite
        .monitors
        .iter()
        .filter(|monitor| monitor.service_id == suite.manifest.service_id)
        .cloned()
        .collect::<Vec<_>>();
    ensure_count_at_most(monitors.len(), "service monitors")?;
    monitors.sort_by(|left, right| {
        left.service_id
            .cmp(&right.service_id)
            .then_with(|| left.monitor_ref.cmp(&right.monitor_ref))
            .then_with(|| left.observer_ref.cmp(&right.observer_ref))
    });
    Ok(monitors)
}

fn failure_marker_value(suite: &SupervisionSuite) -> PackedValue {
    let field = molten_preserves_core::view::FieldLabel;
    record("service-failure-v1", vec![
        string(SERVICE_FAILURE_MARKER_SCHEMA),
        string_field(field("service-id"), &suite.manifest.service_id),
        string_field(field("manifest"), &suite.manifest.manifest_ref),
        refs_field("prior-lifecycle", &suite.evidence.prior_lifecycle_refs),
        refs_field("effect-log", &suite.evidence.effect_log_refs),
        passing_checks(&["canonical-service-failure", "logical-supervision", "replay-bound"]),
    ])
}

/// A `<service-status-v1 ...>` for the suite's service in `state`, citing `failure_refs`.
pub(super) fn supervision_status_value(
    suite: &SupervisionSuite,
    state: &str,
    failure_refs: Vec<String>,
    restart_count: u64,
    monitor_refs: &[String],
) -> Result<PackedValue> {
    unit_status_value(&UnitStatusInput {
        service_id: suite.manifest.service_id.clone(),
        state: state.to_string(),
        manifest_ref: Some(suite.manifest.manifest_ref.clone()),
        demand_refs: Vec::new(),
        dependency_status_refs: Vec::new(),
        readiness_assertion_refs: Vec::new(),
        failure_refs,
        restart_count,
        monitor_refs: monitor_refs.to_vec(),
        replay_refs: suite.evidence.prior_lifecycle_refs.clone(),
    })
}

fn failure_status_value(suite: &SupervisionSuite, failure_ref: &str, monitor_refs: &[String]) -> Result<PackedValue> {
    supervision_status_value(suite, "failed", vec![failure_ref.to_string()], suite.restart_attempt, monitor_refs)
}

struct MonitorNotificationRefs<'a> {
    failure_ref: &'a str,
    failure_status_ref: &'a str,
}

fn monitor_notification_values(
    monitors: &[UnitMonitor],
    suite: &SupervisionSuite,
    refs: MonitorNotificationRefs<'_>,
) -> Vec<PackedValue> {
    let field = molten_preserves_core::view::FieldLabel;
    monitors
        .iter()
        .map(|monitor| {
            record("service-monitor-notification-v1", vec![
                string(SERVICE_MONITOR_NOTIFICATION_SCHEMA),
                string_field(field("service-id"), &suite.manifest.service_id),
                string_field(field("monitor"), &monitor.monitor_ref),
                string_field(field("observer"), &monitor.observer_ref),
                string_field(field("failure"), refs.failure_ref),
                string_field(field("status"), refs.failure_status_ref),
                passing_checks(&["monitor-order-bound", "logical-notification", "failure-bound"]),
            ])
        })
        .collect()
}

fn supervision_refs(
    suite: &SupervisionSuite,
    monitor_refs: &[String],
    notification_refs: &[String],
) -> Result<Vec<String>> {
    let total = suite
        .links
        .len()
        .checked_add(monitor_refs.len())
        .and_then(|total| total.checked_add(notification_refs.len()))
        .ok_or_else(|| denied("service supervision ref count overflow"))?;
    let mut refs = Vec::with_capacity(total);
    refs.extend(suite.links.iter().map(|link| link.link_ref.clone()));
    refs.extend_from_slice(monitor_refs);
    refs.extend_from_slice(notification_refs);
    Ok(refs)
}

fn failure_lifecycle_receipt(
    suite: &SupervisionSuite,
    failure_status_ref: &str,
    supervision_refs: &[String],
) -> Result<PackedValue> {
    unit_lifecycle_receipt_value(&UnitLifecycleReceiptInput {
        operation: "fail".to_string(),
        decision: "pass".to_string(),
        service_id: suite.manifest.service_id.clone(),
        manifest_ref: Some(suite.manifest.manifest_ref.clone()),
        status_ref: Some(failure_status_ref.to_string()),
        authority_refs: suite.evidence.authority_refs.clone(),
        resource_refs: suite.evidence.resource_refs.clone(),
        effect_profile_refs: suite.evidence.effect_log_refs.clone(),
        supervision_refs: supervision_refs.to_vec(),
        diagnostics: Vec::new(),
    })
}

fn status_values(failure_status: PackedValue, final_statuses: Vec<PackedValue>) -> Result<Vec<PackedValue>> {
    let total = final_statuses.len().checked_add(1).ok_or_else(|| denied("service status count overflow"))?;
    let mut statuses = Vec::with_capacity(total);
    statuses.push(failure_status);
    statuses.extend(final_statuses);
    Ok(statuses)
}
