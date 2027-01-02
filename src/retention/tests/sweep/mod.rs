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
    assert!(!input.decision.is_empty());
    assert!(!input.object_ref.is_empty());
    let has_unchanged_plan = input.plan_ref.is_some() && input.plan_ref == input.recomputed_plan_ref;
    let has_tombstone_binding =
        !molten_retention_core::vocab::is_destructive_action(input.action) || input.tombstone_ref.is_some();
    crate::codec::record("retention-gc-execute-v1", vec![
        crate::codec::string(crate::codec::RETENTION_GC_EXECUTE_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("mode", vec![crate::codec::string("execute-gate")]),
        crate::codec::record("subsystem", vec![crate::codec::string(input.subsystem)]),
        crate::codec::record("action", vec![crate::codec::string(input.action)]),
        object_record(input.object_ref, ObjectKind(input.object_kind)),
        crate::codec::record("class", vec![crate::codec::string(input.retention_class)]),
        crate::codec::record("apply", vec![optional_ref_record(input.apply_ref)]),
        crate::codec::record("plan", vec![optional_ref_record(input.plan_ref)]),
        crate::codec::record("recomputed-plan", vec![optional_ref_record(input.recomputed_plan_ref)]),
        crate::codec::record("retention-receipt", vec![optional_ref_record(input.retention_receipt_ref)]),
        crate::codec::record("tombstone", vec![optional_ref_record(input.tombstone_ref)]),
        crate::codec::record("diagnostics", vec![text_sequence(input.diagnostics)]),
        checks_record(&[
            ("apply-ref-required", if input.apply_ref.is_some() { "pass" } else { "deny" }),
            ("apply-decision-pass", if input.decision == "pass" { "pass" } else { "deny" }),
            ("apply-plan-unchanged", if has_unchanged_plan { "pass" } else { "deny" }),
            (
                "retention-receipt-bound",
                if input.retention_receipt_ref.is_some() {
                    "pass"
                } else {
                    "deny"
                },
            ),
            ("tombstone-bound", if has_tombstone_binding { "pass" } else { "deny" }),
            ("execute-gate-is-not-authority", "pass"),
            ("normal-admission-still-required", "pass"),
            ("remote-clearance-import-still-required", "pass"),
        ]),
    ])
}
