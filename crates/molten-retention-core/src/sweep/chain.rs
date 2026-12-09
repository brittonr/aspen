//! The lifecycle verdict over one plan, apply, execution gate, and audit: every step passed, and
//! every step links to the others under one scope.

/// The four lifecycle artifacts; a missing one denies the lifecycle.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, Copy)]
pub struct GcLifecycleInput<'a> {
    pub plan: Option<&'a crate::sweep::draft::GcPlan>,
    pub apply: Option<&'a crate::sweep::commit::GcApply>,
    pub execution: Option<&'a crate::sweep::launch::GcExecutionGate>,
    pub audit: Option<&'a crate::sweep::trail::GcAudit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcLifecycleDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
}

/// `[subsystem, action, object ref, object kind, class]`.
type Scope<'a> = [&'a str; 5];

/// The first missing artifact, or every failed step and broken link plus the audit's diagnostics.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn evaluate_gc_lifecycle(input: GcLifecycleInput<'_>) -> GcLifecycleDecision {
    let Some(plan) = input.plan else {
        return lifecycle_decision(vec!["retention-gc-lifecycle-plan-missing".to_string()]);
    };
    let Some(apply) = input.apply else {
        return lifecycle_decision(vec!["retention-gc-lifecycle-apply-missing".to_string()]);
    };
    let Some(execution) = input.execution else {
        return lifecycle_decision(vec!["retention-gc-lifecycle-execution-missing".to_string()]);
    };
    let Some(audit) = input.audit else {
        return lifecycle_decision(vec!["retention-gc-lifecycle-audit-missing".to_string()]);
    };
    let steps = Steps {
        plan,
        apply,
        execution,
        audit,
    };
    let mut diagnostics = Vec::new();
    push_flagged(&mut diagnostics, &decision_checks(&steps));
    push_flagged(&mut diagnostics, &scope_checks(&steps));
    push_flagged(&mut diagnostics, &link_checks(&steps));
    diagnostics.extend(audit.diagnostics.iter().cloned());
    lifecycle_decision(diagnostics)
}

struct Steps<'a> {
    plan: &'a crate::sweep::draft::GcPlan,
    apply: &'a crate::sweep::commit::GcApply,
    execution: &'a crate::sweep::launch::GcExecutionGate,
    audit: &'a crate::sweep::trail::GcAudit,
}

fn push_flagged(diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>, checks: &[(bool, &str)]) {
    for (is_broken, note) in checks {
        if *is_broken {
            diagnostics.push_item((*note).to_string());
        }
    }
}

fn decision_checks(steps: &Steps<'_>) -> [(bool, &'static str); 4] {
    [
        (steps.plan.decision != "pass", "retention-gc-lifecycle-plan-not-pass"),
        (steps.apply.decision != "pass", "retention-gc-lifecycle-apply-not-pass"),
        (steps.execution.decision != "pass", "retention-gc-lifecycle-execution-not-pass"),
        (steps.audit.decision != "pass", "retention-gc-lifecycle-audit-not-pass"),
    ]
}

fn scope_checks(steps: &Steps<'_>) -> [(bool, &'static str); 3] {
    let plan: Scope<'_> = [
        &steps.plan.subsystem,
        &steps.plan.action,
        &steps.plan.object_ref,
        &steps.plan.object_kind,
        &steps.plan.retention_class,
    ];
    let apply: Scope<'_> = [
        &steps.apply.subsystem,
        &steps.apply.action,
        &steps.apply.object_ref,
        &steps.apply.object_kind,
        &steps.apply.retention_class,
    ];
    let execution: Scope<'_> = [
        &steps.execution.subsystem,
        &steps.execution.action,
        &steps.execution.object_ref,
        &steps.execution.object_kind,
        &steps.execution.retention_class,
    ];
    let audit: Scope<'_> = [
        &steps.audit.subsystem,
        &steps.audit.action,
        &steps.audit.object_ref,
        &steps.audit.object_kind,
        &steps.audit.retention_class,
    ];
    [
        (plan != apply, "retention-gc-lifecycle-plan-apply-scope-mismatch"),
        (apply != execution, "retention-gc-lifecycle-apply-execution-scope-mismatch"),
        (execution != audit, "retention-gc-lifecycle-execution-audit-scope-mismatch"),
    ]
}

fn link_checks(steps: &Steps<'_>) -> [(bool, &'static str); 13] {
    let Steps {
        plan,
        apply,
        execution,
        audit,
    } = steps;
    let plan_ref = Some(plan.plan_ref.as_str());
    let apply_ref = Some(apply.apply_ref.as_str());
    [
        (apply.plan_ref != plan.plan_ref, "retention-gc-lifecycle-apply-plan-mismatch"),
        (apply.recomputed_plan_ref != plan.plan_ref, "retention-gc-lifecycle-recomputed-plan-mismatch"),
        (execution.apply_ref.as_deref() != apply_ref, "retention-gc-lifecycle-execution-apply-mismatch"),
        (execution.plan_ref.as_deref() != plan_ref, "retention-gc-lifecycle-execution-plan-mismatch"),
        (
            execution.recomputed_plan_ref.as_deref() != Some(apply.recomputed_plan_ref.as_str()),
            "retention-gc-lifecycle-execution-recomputed-plan-mismatch",
        ),
        (
            execution.retention_receipt_ref != apply.retention_receipt_ref,
            "retention-gc-lifecycle-execution-receipt-mismatch",
        ),
        (
            execution.tombstone_ref != apply.tombstone_ref,
            "retention-gc-lifecycle-execution-tombstone-mismatch",
        ),
        (audit.plan_ref.as_deref() != plan_ref, "retention-gc-lifecycle-audit-plan-mismatch"),
        (audit.apply_ref.as_deref() != apply_ref, "retention-gc-lifecycle-audit-apply-mismatch"),
        (audit.execution_ref != execution.execution_ref, "retention-gc-lifecycle-audit-execution-mismatch"),
        (
            audit.retention_receipt_ref != apply.retention_receipt_ref,
            "retention-gc-lifecycle-audit-receipt-mismatch",
        ),
        (audit.tombstone_ref != apply.tombstone_ref, "retention-gc-lifecycle-audit-tombstone-mismatch"),
        (
            crate::vocab::is_destructive_action(&plan.action) && apply.tombstone_ref.is_none(),
            "retention-gc-lifecycle-tombstone-missing",
        ),
    ]
}

fn lifecycle_decision(mut diagnostics: Vec<String>) -> GcLifecycleDecision {
    diagnostics.sort();
    diagnostics.dedup();
    GcLifecycleDecision {
        decision: crate::vocab::pass_or_deny(diagnostics.is_empty()).to_string(),
        diagnostics,
    }
}
