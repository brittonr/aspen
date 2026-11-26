//! GC plan, apply, execution gate, audit and lifecycle chain.

mod applying;
mod auditing;
mod drafting;

use super::support::*;

/// Fields of a `retention-gc-execute-v1` record, for writing forged executions straight to the
/// store.
struct ForgedExecutionInput<'a> {
    decision: &'a str,
    subsystem: &'a str,
    action: &'a str,
    object_ref: &'a str,
    object_kind: &'a str,
    retention_class: &'a str,
    apply_ref: Option<&'a str>,
    plan_ref: Option<&'a str>,
    recomputed_plan_ref: Option<&'a str>,
    retention_receipt_ref: Option<&'a str>,
    tombstone_ref: Option<&'a str>,
    diagnostics: &'a [String],
}

/// The shell's execution-gate record built from arbitrary links (no input validation).
fn forged_execution_value(input: &ForgedExecutionInput<'_>) -> preserves::IOValue {
    let has_unchanged_plan = input.plan_ref.is_some() && input.plan_ref == input.recomputed_plan_ref;
    let has_tombstone_binding =
        !molten_retention_core::vocab::is_destructive_action(input.action) || input.tombstone_ref.is_some();
    crate::preserves_rail::record("retention-gc-execute-v1", vec![
        crate::preserves_rail::string(crate::preserves_rail::RETENTION_GC_EXECUTE_SCHEMA),
        crate::preserves_rail::record("decision", vec![crate::preserves_rail::string(input.decision)]),
        crate::preserves_rail::record("mode", vec![crate::preserves_rail::string("execute-gate")]),
        crate::preserves_rail::record("subsystem", vec![crate::preserves_rail::string(input.subsystem)]),
        crate::preserves_rail::record("action", vec![crate::preserves_rail::string(input.action)]),
        object_record(input.object_ref, input.object_kind),
        crate::preserves_rail::record("class", vec![crate::preserves_rail::string(input.retention_class)]),
        crate::preserves_rail::record("apply", vec![optional_ref_record(input.apply_ref)]),
        crate::preserves_rail::record("plan", vec![optional_ref_record(input.plan_ref)]),
        crate::preserves_rail::record("recomputed-plan", vec![optional_ref_record(input.recomputed_plan_ref)]),
        crate::preserves_rail::record("retention-receipt", vec![optional_ref_record(input.retention_receipt_ref)]),
        crate::preserves_rail::record("tombstone", vec![optional_ref_record(input.tombstone_ref)]),
        crate::preserves_rail::record("diagnostics", vec![text_sequence(input.diagnostics)]),
        checks_record(&[
            ("apply-ref-required", molten_retention_core::vocab::pass_or_deny(input.apply_ref.is_some())),
            ("apply-decision-pass", molten_retention_core::vocab::pass_or_deny(input.decision == "pass")),
            ("apply-plan-unchanged", molten_retention_core::vocab::pass_or_deny(has_unchanged_plan)),
            (
                "retention-receipt-bound",
                molten_retention_core::vocab::pass_or_deny(input.retention_receipt_ref.is_some()),
            ),
            ("tombstone-bound", molten_retention_core::vocab::pass_or_deny(has_tombstone_binding)),
            ("execute-gate-is-not-authority", "pass"),
            ("normal-admission-still-required", "pass"),
            ("remote-clearance-import-still-required", "pass"),
        ]),
    ])
}
