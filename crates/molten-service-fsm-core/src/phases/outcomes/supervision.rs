//! Monitor receipts and supervisor restart decisions.

use molten_preserves_core::build::*;
use molten_preserves_core::schema::*;

use crate::denial::*;
use crate::phases::records::*;
use crate::phases::values::*;
use crate::phases::vocabulary::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A monitor observing a child failure: it never escalates authority, and denies without a policy.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn monitor_receipt(input: &MonitorInput<'_>) -> Result<MonitorReceipt> {
    validate_monitor_input(input)?;
    let mut diagnostics = Vec::with_capacity(MAX_DIAGNOSTICS.min(1));
    if input.policy_refs.is_empty() {
        diagnostics.push("monitor requires policy ref".to_owned());
    }
    let decision = decision_for(&diagnostics, "pass");
    let label = molten_preserves_core::view::FieldLabel;
    let mut fields = vec![
        string(LIFECYCLE_MONITOR_RECEIPT_SCHEMA),
        molten_dataspace_core::datum::labelled_string(label("observer"), input.observer_id),
        molten_dataspace_core::datum::labelled_string(label("child"), input.child_id),
        molten_dataspace_core::datum::labelled_string(label("child-failure-ref"), input.child_failure_ref),
        refs_field("policy", input.policy_refs),
        refs_field("evidence", input.evidence_refs),
        record("authority-escalated", vec![false_value()]),
    ];
    fields.extend(receipt_trailer(decision, &diagnostics, input.logical_step));
    let value = record("lifecycle-monitor-receipt-v1", fields);
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!input.observer_id.trim().is_empty());
    Ok(MonitorReceipt {
        receipt_ref: canonical_hash(&value),
        decision: decision.to_owned(),
        diagnostics,
        value,
    })
}

/// A supervisor's restart decision: `restart` when the strategy and window admit it, `deny` with
/// the reason otherwise.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn supervisor_decision_receipt(input: &SupervisorDecisionInput<'_>) -> Result<SupervisorDecisionReceipt> {
    validate_supervisor_input(input)?;
    let diagnostics = restart_diagnostics(input);
    let decision = decision_for(&diagnostics, "restart");
    let label = molten_preserves_core::view::FieldLabel;
    let mut fields = vec![
        string(LIFECYCLE_SUPERVISOR_DECISION_SCHEMA),
        molten_dataspace_core::datum::labelled_string(label("supervisor"), &input.policy.supervisor_id),
        molten_dataspace_core::datum::labelled_string(label("child"), input.child_id),
        molten_dataspace_core::datum::labelled_string(label("strategy"), input.policy.strategy.as_str()),
        restart_window_value(input.policy.restart_window.as_ref()),
        record("restart-count", vec![u64_value(input.restart_count_in_window)]),
        molten_dataspace_core::datum::labelled_string(label("child-failure-ref"), input.child_failure_ref),
        refs_field("policy", &input.policy.policy_refs),
        refs_field("evidence", input.evidence_refs),
    ];
    fields.extend(receipt_trailer(decision, &diagnostics, input.logical_step));
    let value = record("lifecycle-supervisor-decision-v1", fields);
    debug_assert_eq!(decision == "restart", diagnostics.is_empty());
    debug_assert!(!input.child_id.trim().is_empty());
    Ok(SupervisorDecisionReceipt {
        receipt_ref: canonical_hash(&value),
        decision: decision.to_owned(),
        diagnostics,
        value,
    })
}

fn restart_diagnostics(input: &SupervisorDecisionInput<'_>) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(MAX_DIAGNOSTICS.min(2));
    let reason = match input.policy.strategy {
        RestartStrategy::Never => Some("restart strategy never denies restart"),
        RestartStrategy::OneForOne => None,
        RestartStrategy::Bounded => bounded_restart_denial(input),
    };
    diagnostics.extend(reason.map(ToOwned::to_owned));
    diagnostics
}

fn bounded_restart_denial(input: &SupervisorDecisionInput<'_>) -> Option<&'static str> {
    let Some(window) = input.policy.restart_window.as_ref() else {
        return Some("bounded restart strategy requires restart window");
    };
    if input.logical_step < window.start_step || input.logical_step > window.end_step {
        return Some("restart outside logical-time window");
    }
    (input.restart_count_in_window >= window.max_restarts).then_some("restart budget exhausted")
}

fn validate_monitor_input(input: &MonitorInput<'_>) -> Result<()> {
    if input.observer_id.trim().is_empty() || input.child_id.trim().is_empty() {
        return Err(denial("monitor observer and child ids must be non-empty"));
    }
    validate_content_ref(input.child_failure_ref)?;
    validate_refs("policy", input.policy_refs)?;
    validate_refs("evidence", input.evidence_refs)
}

fn validate_supervisor_input(input: &SupervisorDecisionInput<'_>) -> Result<()> {
    if input.policy.supervisor_id.trim().is_empty() || input.child_id.trim().is_empty() {
        return Err(denial("supervisor and child ids must be non-empty"));
    }
    validate_content_ref(input.child_failure_ref)?;
    validate_refs("policy", &input.policy.policy_refs)?;
    validate_refs("evidence", input.evidence_refs)?;
    if input.policy.restart_window.as_ref().is_some_and(|window| window.end_step < window.start_step) {
        return Err(denial("restart window end precedes start"));
    }
    Ok(())
}
