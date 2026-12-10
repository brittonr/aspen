//! Refs, counts, renderings and denial texts the shell produced before extraction, by label, and
//! the assertions that hold the kernel to them.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod records;
mod renderings;

/// The golden captured under `label`.
fn golden(label: &str) -> &'static str {
    records::RECORDS
        .iter()
        .chain(renderings::RENDERINGS)
        .find(|(name, _)| *name == label)
        .map(|(_, value)| *value)
        .unwrap_or_else(|| panic!("no golden for {label}"))
}

/// Asserts `actual` against the golden captured under `label`.
pub(super) fn check(label: &str, actual: &str) {
    assert_eq!(actual, golden(label), "parity {label}");
}

pub(super) fn check_ref(label: &str, value: &PackedValue) {
    check(label, &canonical_hash(value));
}

/// Asserts the denial renders the shell's `Failure` text.
pub(super) fn check_error<T: core::fmt::Debug>(label: &str, result: crate::denial::Result<T>) {
    check(label, &result.expect_err("expected denial").shell_display());
}

/// Asserts the gate decision, counts, diagnostics and receipt identity of `report`.
pub(super) fn check_gate(label: &str, report: &PackedValue) {
    let gate = gate_service_supervision_report(report).expect("gate");
    let rendered = format!(
        "{} {} {:?} {} {} {} {:?}",
        gate.receipt_ref,
        gate.decision,
        gate.restart_decision,
        gate.status_count,
        gate.monitor_count,
        gate.cleanup_count,
        gate.diagnostics
    );
    check(&format!("{label}.gate"), &rendered);
    let receipt = parse_service_supervision_gate_receipt(&gate.value).expect("receipt");
    check(&format!("{label}.gate.receipt"), &receipt.receipt_ref);
}
