//! The status of each artifact an execution gate links to, read and scope-checked for its audit.

use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

const AUDIT_DIAGNOSTICS: &str = "retention GC audit diagnostics";

/// `[subsystem, action, object ref, object kind, class]`; receipts and tombstones carry no
/// subsystem and compare the last four.
type Scope<'a> = [&'a str; 5];

/// The step statuses and sorted, deduplicated diagnostics of one audit.
pub struct AuditFacts {
    pub apply_decision: String,
    pub plan_ref: Option<String>,
    pub plan_decision: String,
    pub retention_receipt_decision: String,
    pub tombstone_status: String,
    pub diagnostics: Vec<String>,
}

struct ApplyStatus {
    decision: String,
    plan_ref: Option<String>,
}

fn is_same_step_scope(scope: &Scope<'_>, step: [&str; 4]) -> bool {
    scope[1..] == step
}

/// Reads the apply, plan, receipt, and tombstone `execution` links, in that order; a link that
/// cannot be read fails the audit.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn audit_facts<S: crate::port::Store + ?Sized>(
    store: &S,
    execution: &crate::sweep::launch::GcExecutionGate,
) -> crate::sweep::StoreResult<AuditFacts, S> {
    let scope: Scope<'_> = [
        execution.subsystem.as_str(),
        &execution.action,
        &execution.object_ref,
        &execution.object_kind,
        &execution.retention_class,
    ];
    let mut diagnostics = Vec::new();
    if execution.decision != "pass" {
        push_note(&mut diagnostics, "retention-gc-audit-execution-not-pass", AUDIT_DIAGNOSTICS)?;
        extend_bounded(&mut diagnostics, execution.diagnostics.clone(), MAX_DIAGNOSTICS, AUDIT_DIAGNOSTICS)?;
    }
    let (apply, apply_notes) = apply_status(store, execution, &scope)?;
    extend_bounded(&mut diagnostics, apply_notes, MAX_DIAGNOSTICS, AUDIT_DIAGNOSTICS)?;
    let (plan_decision, plan_notes) = plan_status(store, apply.plan_ref.as_deref(), &scope)?;
    extend_bounded(&mut diagnostics, plan_notes, MAX_DIAGNOSTICS, AUDIT_DIAGNOSTICS)?;
    let (retention_receipt_decision, receipt_notes) = receipt_status(store, execution, &scope)?;
    extend_bounded(&mut diagnostics, receipt_notes, MAX_DIAGNOSTICS, AUDIT_DIAGNOSTICS)?;
    let (tombstone_status, tombstone_notes) = tombstone_status(store, execution, &scope)?;
    extend_bounded(&mut diagnostics, tombstone_notes, MAX_DIAGNOSTICS, AUDIT_DIAGNOSTICS)?;
    diagnostics.sort();
    diagnostics.dedup();
    debug_assert!(execution.decision == "pass" || !diagnostics.is_empty());
    debug_assert!(!apply.decision.is_empty());
    Ok(AuditFacts {
        apply_decision: apply.decision,
        plan_ref: apply.plan_ref,
        plan_decision,
        retention_receipt_decision,
        tombstone_status,
        diagnostics,
    })
}

fn apply_status<S: crate::port::Store + ?Sized>(
    store: &S,
    execution: &crate::sweep::launch::GcExecutionGate,
    scope: &Scope<'_>,
) -> crate::sweep::StoreResult<(ApplyStatus, Vec<String>), S> {
    let mut diagnostics = Vec::new();
    let Some(apply_ref) = execution.apply_ref.as_deref() else {
        push_note(&mut diagnostics, "retention-gc-audit-apply-missing", AUDIT_DIAGNOSTICS)?;
        return Ok((
            ApplyStatus {
                decision: "missing".to_string(),
                plan_ref: execution.plan_ref.clone(),
            },
            diagnostics,
        ));
    };
    let apply = crate::sweep::commit::read_gc_apply(store, apply_ref)?;
    let apply_scope: Scope<'_> = [
        apply.subsystem.as_str(),
        &apply.action,
        &apply.object_ref,
        &apply.object_kind,
        &apply.retention_class,
    ];
    let links = [
        (apply.decision != "pass", "retention-gc-audit-apply-not-pass"),
        (*scope != apply_scope, "retention-gc-audit-apply-scope-mismatch"),
        (
            execution.plan_ref.as_deref().is_some_and(|reference| reference != apply.plan_ref),
            "retention-gc-audit-execution-apply-plan-mismatch",
        ),
        (
            execution.retention_receipt_ref.is_some() && execution.retention_receipt_ref != apply.retention_receipt_ref,
            "retention-gc-audit-execution-apply-receipt-mismatch",
        ),
        (
            execution.tombstone_ref.is_some() && execution.tombstone_ref != apply.tombstone_ref,
            "retention-gc-audit-execution-apply-tombstone-mismatch",
        ),
    ];
    for (is_broken, text) in links {
        if is_broken {
            push_note(&mut diagnostics, text, AUDIT_DIAGNOSTICS)?;
        }
    }
    debug_assert!(apply.decision == "pass" || !diagnostics.is_empty());
    debug_assert!(*scope == apply_scope || !diagnostics.is_empty());
    Ok((
        ApplyStatus {
            decision: apply.decision,
            plan_ref: execution.plan_ref.clone().or(Some(apply.plan_ref)),
        },
        diagnostics,
    ))
}

fn plan_status<S: crate::port::Store + ?Sized>(
    store: &S,
    plan_ref: Option<&str>,
    scope: &Scope<'_>,
) -> crate::sweep::StoreResult<(String, Vec<String>), S> {
    let mut diagnostics = Vec::new();
    let Some(reference) = plan_ref else {
        push_note(&mut diagnostics, "retention-gc-audit-plan-missing", AUDIT_DIAGNOSTICS)?;
        return Ok(("missing".to_string(), diagnostics));
    };
    let plan = crate::sweep::draft::read_gc_plan(store, reference)?;
    if plan.decision != "pass" {
        push_note(&mut diagnostics, "retention-gc-audit-plan-not-pass", AUDIT_DIAGNOSTICS)?;
    }
    let plan_scope: Scope<'_> = [
        plan.subsystem.as_str(),
        &plan.action,
        &plan.object_ref,
        &plan.object_kind,
        &plan.retention_class,
    ];
    if *scope != plan_scope {
        push_note(&mut diagnostics, "retention-gc-audit-plan-scope-mismatch", AUDIT_DIAGNOSTICS)?;
    }
    debug_assert!(plan.decision == "pass" || !diagnostics.is_empty());
    debug_assert!(*scope == plan_scope || !diagnostics.is_empty());
    Ok((plan.decision, diagnostics))
}

fn receipt_status<S: crate::port::Store + ?Sized>(
    store: &S,
    execution: &crate::sweep::launch::GcExecutionGate,
    scope: &Scope<'_>,
) -> crate::sweep::StoreResult<(String, Vec<String>), S> {
    let mut diagnostics = Vec::new();
    let Some(receipt_ref) = execution.retention_receipt_ref.as_deref() else {
        push_note(&mut diagnostics, "retention-gc-audit-retention-receipt-missing", AUDIT_DIAGNOSTICS)?;
        return Ok(("missing".to_string(), diagnostics));
    };
    let receipt = crate::holds::verdict::read_receipt(store, receipt_ref)?;
    if receipt.decision != "pass" {
        push_note(&mut diagnostics, "retention-gc-audit-retention-receipt-not-pass", AUDIT_DIAGNOSTICS)?;
    }
    let step: [&str; 4] = [
        receipt.action.as_str(),
        &receipt.object_ref,
        &receipt.object_kind,
        &receipt.retention_class,
    ];
    if !is_same_step_scope(scope, step) {
        push_note(&mut diagnostics, "retention-gc-audit-retention-receipt-scope-mismatch", AUDIT_DIAGNOSTICS)?;
    }
    debug_assert!(receipt.decision == "pass" || !diagnostics.is_empty());
    debug_assert!(is_same_step_scope(scope, step) || !diagnostics.is_empty());
    Ok((receipt.decision, diagnostics))
}

fn tombstone_status<S: crate::port::Store + ?Sized>(
    store: &S,
    execution: &crate::sweep::launch::GcExecutionGate,
    scope: &Scope<'_>,
) -> crate::sweep::StoreResult<(String, Vec<String>), S> {
    let mut diagnostics = Vec::new();
    let Some(tombstone_ref) = execution.tombstone_ref.as_deref() else {
        if is_destructive_action(&execution.action) {
            push_note(&mut diagnostics, "retention-gc-audit-tombstone-missing", AUDIT_DIAGNOSTICS)?;
            return Ok(("missing".to_string(), diagnostics));
        }
        return Ok(("not-required".to_string(), diagnostics));
    };
    let tombstone = crate::holds::verdict::read_tombstone(store, tombstone_ref)?;
    let step: [&str; 4] = [
        tombstone.action.as_str(),
        &tombstone.object_ref,
        &tombstone.object_kind,
        &tombstone.retention_class,
    ];
    if !is_same_step_scope(scope, step) {
        push_note(&mut diagnostics, "retention-gc-audit-tombstone-scope-mismatch", AUDIT_DIAGNOSTICS)?;
    }
    if execution
        .retention_receipt_ref
        .as_deref()
        .is_some_and(|receipt_ref| tombstone.receipt_ref != receipt_ref)
    {
        push_note(&mut diagnostics, "retention-gc-audit-tombstone-receipt-mismatch", AUDIT_DIAGNOSTICS)?;
    }
    debug_assert!(is_same_step_scope(scope, step) || !diagnostics.is_empty());
    debug_assert!(!tombstone.object_ref.is_empty());
    Ok(("present".to_string(), diagnostics))
}
