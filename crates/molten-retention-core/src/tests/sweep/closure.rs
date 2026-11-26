// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! Execution gates, audits, and the lifecycle verdict over a stored plan and apply.

use super::*;

#[test]
fn execution_gate_passes_for_a_passing_apply() {
    let mut fixture = remote_fixture("execute-pass");
    let flow = passing_flow(&mut fixture);
    let execution = &flow.execution;
    assert_eq!(execution.decision, "pass");
    assert_eq!(execution.diagnostics, Vec::<String>::new());
    assert_eq!(execution.apply_ref.as_deref(), Some(flow.apply.apply_ref.as_str()));
    assert_eq!(execution.plan_ref.as_deref(), Some(flow.plan.plan_ref.as_str()));
    assert_eq!(execution.retention_receipt_ref, flow.apply.retention_receipt_ref);
    assert_eq!(execution.tombstone_ref, flow.apply.tombstone_ref);
    assert_eq!(parse_gc_execution_gate(&execution.value).as_ref(), Ok(execution));
    assert_eq!(read_gc_execution_gate(&fixture.store, &execution.execution_ref).as_ref(), Ok(execution));
}

#[test]
fn execution_gate_denies_scope_mismatch() {
    let mut fixture = remote_fixture("execute-scope");
    let (_, outcome) = stored_apply(&mut fixture);
    let mut input = gate_input(&fixture.object_ref, Some(&outcome.apply.apply_ref));
    input.subsystem = "other-gc";
    let execution = gate_gc_execution(&fixture.store, &input).expect("execution gate");
    assert_eq!(execution.decision, "deny");
    assert_eq!(execution.diagnostics, texts(&["retention-gc-execute-apply-scope-mismatch"]));
}

#[test]
fn execution_gate_denies_missing_or_unreadable_apply() {
    let fixture = remote_fixture("execute-missing");
    let missing = gate_gc_execution(&fixture.store, &gate_input(&fixture.object_ref, None)).expect("missing");
    assert_eq!(missing.decision, "deny");
    assert_eq!(missing.diagnostics, texts(&["retention-gc-execute-apply-missing"]));
    assert_eq!(missing.plan_ref, None);
    let absent_ref = token("absent-apply");
    let input = gate_input(&fixture.object_ref, Some(&absent_ref));
    let unreadable = gate_gc_execution(&fixture.store, &input).expect("unreadable");
    assert_eq!(unreadable.diagnostics, vec![format!(
        "retention-gc-execute-apply-unreadable:io error: missing gc-applies/{absent_ref}"
    )]);
}

#[test]
fn audit_passes_for_a_linked_execution() {
    let mut fixture = remote_fixture("audit-pass");
    let flow = passing_flow(&mut fixture);
    let audit = &flow.audit;
    assert_eq!(audit.decision, "pass");
    assert_eq!(audit.diagnostics, Vec::<String>::new());
    assert_eq!(audit.plan_ref.as_deref(), Some(flow.plan.plan_ref.as_str()));
    let statuses: [&str; 5] = [
        &audit.plan_decision,
        &audit.apply_decision,
        &audit.execution_decision,
        &audit.retention_receipt_decision,
        &audit.tombstone_status,
    ];
    assert_eq!(statuses, ["pass", "pass", "pass", "pass", "present"]);
    assert_eq!(parse_gc_audit(&audit.value).as_ref(), Ok(audit));
    fixture.store.insert(Directory::GcAudits, &audit.value);
    assert_eq!(read_gc_audit(&fixture.store, &audit.audit_ref).as_ref(), Ok(audit));
}

#[test]
fn audit_denies_missing_tombstone() {
    let mut fixture = remote_fixture("audit-tombstone");
    let (plan, outcome) = stored_apply(&mut fixture);
    let forged = execution_gate_value(&ExecutionGateValueInput {
        decision: "pass",
        subsystem: SUBSYSTEM,
        action: ACTION_DELETE,
        object_ref: &fixture.object_ref,
        object_kind: KIND,
        retention_class: CLASS_DURABLE_VALUE,
        apply_ref: Some(&outcome.apply.apply_ref),
        plan_ref: Some(&plan.plan_ref),
        recomputed_plan_ref: Some(&plan.plan_ref),
        retention_receipt_ref: outcome.apply.retention_receipt_ref.as_deref(),
        tombstone_ref: None,
        diagnostics: &[],
    })
    .expect("forged execution");
    let execution_ref = fixture.store.insert(Directory::GcExecutes, &forged);
    let audit = audit_gc_execution(&fixture.store, &execution_ref).expect("audit");
    assert_eq!(audit.decision, "deny");
    assert_eq!(audit.tombstone_status, "missing");
    assert_eq!(audit.diagnostics, texts(&["retention-gc-audit-tombstone-missing"]));
}

#[test]
fn lifecycle_passes_for_a_linked_flow() {
    let mut fixture = remote_fixture("lifecycle-pass");
    let flow = passing_flow(&mut fixture);
    let decision = evaluate_gc_lifecycle(GcLifecycleInput {
        plan: Some(&flow.plan),
        apply: Some(&flow.apply),
        execution: Some(&flow.execution),
        audit: Some(&flow.audit),
    });
    assert_eq!(decision, GcLifecycleDecision {
        decision: "pass".to_string(),
        diagnostics: Vec::new(),
    });
}

#[test]
fn lifecycle_reports_missing_steps_and_broken_links() {
    let mut fixture = remote_fixture("lifecycle-links");
    let flow = passing_flow(&mut fixture);
    let missing = evaluate_gc_lifecycle(GcLifecycleInput {
        plan: Some(&flow.plan),
        apply: None,
        execution: Some(&flow.execution),
        audit: Some(&flow.audit),
    });
    assert_eq!(missing.decision, "deny");
    assert_eq!(missing.diagnostics, texts(&["retention-gc-lifecycle-apply-missing"]));
    let mut other_plan = flow.plan.clone();
    other_plan.plan_ref = token("other-plan");
    let broken = evaluate_gc_lifecycle(GcLifecycleInput {
        plan: Some(&other_plan),
        apply: Some(&flow.apply),
        execution: Some(&flow.execution),
        audit: Some(&flow.audit),
    });
    assert_eq!(broken.decision, "deny");
    assert_eq!(
        broken.diagnostics,
        texts(&[
            "retention-gc-lifecycle-apply-plan-mismatch",
            "retention-gc-lifecycle-audit-plan-mismatch",
            "retention-gc-lifecycle-execution-plan-mismatch",
            "retention-gc-lifecycle-recomputed-plan-mismatch",
        ])
    );
}
