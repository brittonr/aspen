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
pub(super) fn check(label: molten_preserves_core::view::FieldLabel<'_>, actual: &str) {
    assert_eq!(actual, golden(label.as_str()), "parity {}", label.as_str());
}

pub(super) fn check_ref(label: &str, value: &PackedValue) {
    check(molten_preserves_core::view::FieldLabel(label), &canonical_hash(value));
}

/// Asserts the denial renders the shell's `Failure` text.
pub(super) fn check_error<T: core::fmt::Debug>(label: &str, result: crate::denial::Result<T>) {
    check(
        molten_preserves_core::view::FieldLabel(label),
        &result.expect_err("expected denial").shell_display(),
    );
}

/// Asserts the gate decision, counts, diagnostics and receipt identity of `report`.
pub(super) fn check_gate(label: &str, report: &PackedValue) {
    let gate = gate_supervision_report(report).expect("gate");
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
    let gate_label = format!("{label}.gate");
    check(molten_preserves_core::view::FieldLabel(&gate_label), &rendered);
    let receipt = parse_supervision_gate_receipt(&gate.value).expect("receipt");
    let receipt_label = format!("{label}.gate.receipt");
    check(molten_preserves_core::view::FieldLabel(&receipt_label), &receipt.receipt_ref);
}
