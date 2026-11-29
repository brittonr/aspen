// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! One row per lifecycle deny condition: each row edits one field of one step of a passing flow
//! (or drops steps), and the verdict must carry exactly that row's diagnostics. The texts are the
//! pre-extraction shell's (shard `parts/mod/p017` of `src/retention/` at 054b09732).

use super::*;

type Row = (&'static str, fn(&mut Flow), &'static [&'static str]);

fn verdict(flow: &Flow) -> GcLifecycleDecision {
    evaluate_gc_lifecycle(GcLifecycleInput {
        plan: Some(&flow.plan),
        apply: Some(&flow.apply),
        execution: Some(&flow.execution),
        audit: Some(&flow.audit),
    })
}

/// Edits of the step decisions and of each step's scope; a scope edit breaks the comparison with
/// each neighbouring step.
fn step_rows() -> [Row; 8] {
    [
        ("plan not pass", |flow| flow.plan.decision = "deny".into(), &[
            "retention-gc-lifecycle-plan-not-pass",
        ]),
        ("apply not pass", |flow| flow.apply.decision = "deny".into(), &[
            "retention-gc-lifecycle-apply-not-pass",
        ]),
        ("execution not pass", |flow| flow.execution.decision = "deny".into(), &[
            "retention-gc-lifecycle-execution-not-pass",
        ]),
        ("audit not pass", |flow| flow.audit.decision = "deny".into(), &[
            "retention-gc-lifecycle-audit-not-pass",
        ]),
        ("plan scope", |flow| flow.plan.subsystem = "other-gc".into(), &[
            "retention-gc-lifecycle-plan-apply-scope-mismatch",
        ]),
        ("apply scope", |flow| flow.apply.object_kind = "other-kind".into(), &[
            "retention-gc-lifecycle-apply-execution-scope-mismatch",
            "retention-gc-lifecycle-plan-apply-scope-mismatch",
        ]),
        ("execution scope", |flow| flow.execution.retention_class = "other-class".into(), &[
            "retention-gc-lifecycle-apply-execution-scope-mismatch",
            "retention-gc-lifecycle-execution-audit-scope-mismatch",
        ]),
        ("audit scope", |flow| flow.audit.action = "other-action".into(), &[
            "retention-gc-lifecycle-execution-audit-scope-mismatch",
        ]),
    ]
}

/// Edits of the refs the apply and the execution gate carry.
fn forward_link_rows() -> [Row; 9] {
    [
        ("apply plan", |flow| flow.apply.plan_ref = token("other-plan"), &[
            "retention-gc-lifecycle-apply-plan-mismatch",
        ]),
        ("apply recomputed plan", |flow| flow.apply.recomputed_plan_ref = token("other-plan"), &[
            "retention-gc-lifecycle-execution-recomputed-plan-mismatch",
            "retention-gc-lifecycle-recomputed-plan-mismatch",
        ]),
        ("apply ref", |flow| flow.apply.apply_ref = token("other-apply"), &[
            "retention-gc-lifecycle-audit-apply-mismatch",
            "retention-gc-lifecycle-execution-apply-mismatch",
        ]),
        ("apply tombstone missing", |flow| flow.apply.tombstone_ref = None, &[
            "retention-gc-lifecycle-audit-tombstone-mismatch",
            "retention-gc-lifecycle-execution-tombstone-mismatch",
            "retention-gc-lifecycle-tombstone-missing",
        ]),
        ("execution apply", |flow| flow.execution.apply_ref = Some(token("other-apply")), &[
            "retention-gc-lifecycle-execution-apply-mismatch",
        ]),
        ("execution plan", |flow| flow.execution.plan_ref = None, &[
            "retention-gc-lifecycle-execution-plan-mismatch",
        ]),
        (
            "execution recomputed plan",
            |flow| flow.execution.recomputed_plan_ref = Some(token("other-plan")),
            &["retention-gc-lifecycle-execution-recomputed-plan-mismatch"],
        ),
        ("execution receipt", |flow| flow.execution.retention_receipt_ref = None, &[
            "retention-gc-lifecycle-execution-receipt-mismatch",
        ]),
        ("execution tombstone", |flow| flow.execution.tombstone_ref = Some(token("other-tombstone")), &[
            "retention-gc-lifecycle-execution-tombstone-mismatch",
        ]),
    ]
}

/// Edits of the refs the audit carries, of the execution ref it names, and of its diagnostics.
fn audit_link_rows() -> [Row; 7] {
    [
        ("execution ref", |flow| flow.execution.execution_ref = token("other-execution"), &[
            "retention-gc-lifecycle-audit-execution-mismatch",
        ]),
        ("audit plan", |flow| flow.audit.plan_ref = Some(token("other-plan")), &[
            "retention-gc-lifecycle-audit-plan-mismatch",
        ]),
        ("audit apply", |flow| flow.audit.apply_ref = None, &["retention-gc-lifecycle-audit-apply-mismatch"]),
        ("audit execution", |flow| flow.audit.execution_ref = token("other-execution"), &[
            "retention-gc-lifecycle-audit-execution-mismatch",
        ]),
        ("audit receipt", |flow| flow.audit.retention_receipt_ref = Some(token("other-receipt")), &[
            "retention-gc-lifecycle-audit-receipt-mismatch",
        ]),
        ("audit tombstone", |flow| flow.audit.tombstone_ref = None, &[
            "retention-gc-lifecycle-audit-tombstone-mismatch",
        ]),
        ("audit diagnostics", |flow| flow.audit.diagnostics = texts(&["carried-audit-note"]), &[
            "carried-audit-note",
        ]),
    ]
}

#[test]
fn reports_exactly_each_deny_row() {
    let mut fixture = remote_fixture("lifecycle-rows");
    let passing = passing_flow(&mut fixture);
    let rows = step_rows().into_iter().chain(forward_link_rows()).chain(audit_link_rows());
    for (row, edit, expected) in rows {
        let mut flow = passing.clone();
        edit(&mut flow);
        let decision = verdict(&flow);
        assert_eq!((row, decision.decision.as_str(), decision.diagnostics), (row, "deny", texts(expected)));
    }
}

/// `[plan, apply, execution, audit]` presence and the one diagnostic the first absent step gives.
const MISSING_ROWS: [([bool; 4], &str); 5] = [
    ([false, true, true, true], "retention-gc-lifecycle-plan-missing"),
    ([true, true, false, true], "retention-gc-lifecycle-execution-missing"),
    ([true, true, true, false], "retention-gc-lifecycle-audit-missing"),
    ([true, false, true, false], "retention-gc-lifecycle-apply-missing"),
    ([false, false, false, false], "retention-gc-lifecycle-plan-missing"),
];

#[test]
fn reports_the_first_missing_step() {
    let mut fixture = remote_fixture("lifecycle-missing");
    let flow = passing_flow(&mut fixture);
    for ([plan, apply, execution, audit], expected) in MISSING_ROWS {
        let decision = evaluate_gc_lifecycle(GcLifecycleInput {
            plan: plan.then_some(&flow.plan),
            apply: apply.then_some(&flow.apply),
            execution: execution.then_some(&flow.execution),
            audit: audit.then_some(&flow.audit),
        });
        assert_eq!((decision.decision.as_str(), decision.diagnostics), ("deny", texts(&[expected])), "{expected}");
    }
}
