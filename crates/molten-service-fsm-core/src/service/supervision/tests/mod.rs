//! Supervision kernel tests: the shell's scenarios, its Hegel property and the parity goldens.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod denials;
mod goldens;
mod parity;
mod properties;
mod scenarios;

pub(super) fn test_ref(label: &str) -> String {
    canonical_hash(&record("service-supervision-test-ref", vec![string(label)]))
}

pub(super) fn fixture_suite() -> ServiceSupervisionSuite {
    parse_service_supervision_suite(&supervision_fixture_suite_value().expect("fixture suite"))
        .expect("parse fixture suite")
}

/// The suite value of `suite` with `owned_state`, `attempt` and `step` substituted.
pub(super) fn rebuild(
    suite: ServiceSupervisionSuite,
    owned_state: PackedValue,
    attempt: u64,
    step: u64,
) -> PackedValue {
    service_supervision_suite_value(&ServiceSupervisionSuiteInput {
        manifest: suite.manifest.value,
        links: suite.links.into_iter().map(|link| link.value).collect(),
        monitors: suite.monitors.into_iter().map(|monitor| monitor.value).collect(),
        restart_policy: suite.restart_policy.value,
        owned_state,
        restart_attempt: attempt,
        logical_step: step,
        evidence: suite.evidence,
    })
    .expect("rebuild suite")
}

pub(super) fn suite_with_attempt(attempt: u64) -> PackedValue {
    let suite = fixture_suite();
    let owned_state = suite.owned_state.value.clone();
    rebuild(suite, owned_state, attempt, 0)
}

/// The fixture suite with its owned state claiming one foreign ref.
pub(super) fn foreign_owned_state() -> PackedValue {
    let owned = fixture_suite().owned_state;
    service_owned_state_value(&ServiceOwnedStateInput {
        service_id: owned.service_id,
        manifest_ref: owned.manifest_ref,
        owned_assertion_refs: owned.owned_assertion_refs,
        observer_refs: owned.observer_refs,
        live_ref_refs: owned.live_ref_refs,
        exposed_ref_refs: owned.exposed_ref_refs,
        pending_effect_refs: owned.pending_effect_refs,
        foreign_ref_claims: vec![test_ref("foreign")],
    })
    .expect("owned state with foreign claim")
}

pub(super) fn report_from_parts(suite_value: &PackedValue, report: &ServiceSupervisionRun) -> PackedValue {
    service_supervision_report_value(ReportValueInput {
        suite_value,
        failure_markers: &report.failure_markers,
        statuses: &report.statuses,
        lifecycle_receipts: &report.lifecycle_receipts,
        monitor_notifications: &report.monitor_notifications,
        restart_decisions: &report.restart_decisions,
        scheduled_demands: &report.scheduled_demands,
        cleanup_receipts: &report.cleanup_receipts,
        retractions: &report.retractions,
        retention_inputs: &report.retention_inputs,
    })
    .expect("report from parts")
}

/// `value`, a `<label ...>` record of `arity` fields, with field `index` replaced by `field`.
pub(super) fn with_field(
    value: &PackedValue,
    label: &str,
    arity: u64,
    index: usize,
    field: PackedValue,
) -> PackedValue {
    let mut fields = value.symbol_record_fields(label, arity).expect("record").to_vec();
    fields[index] = field;
    record(label, fields)
}
