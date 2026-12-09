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

fn note(
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
    text: &str,
) -> crate::failure::Result<()> {
    push_note(diagnostics, text, AUDIT_DIAGNOSTICS)
}

fn extend_notes(
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
    notes: Vec<String>,
) -> crate::failure::Result<()> {
    extend_bounded(diagnostics, notes, MAX_DIAGNOSTICS, AUDIT_DIAGNOSTICS)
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
        note(&mut diagnostics, "retention-gc-audit-execution-not-pass")?;
        extend_notes(&mut diagnostics, execution.diagnostics.clone())?;
    }
    let mut apply_notes = Vec::new();
    let apply = apply_status(store, execution, &scope, &mut apply_notes)?;
    extend_notes(&mut diagnostics, apply_notes)?;
    let mut plan_notes = Vec::new();
    let plan_decision = plan_status(store, apply.plan_ref.as_deref(), &scope, &mut plan_notes)?;
    extend_notes(&mut diagnostics, plan_notes)?;
    let mut receipt_notes = Vec::new();
    let retention_receipt_decision = receipt_status(store, execution, &scope, &mut receipt_notes)?;
    extend_notes(&mut diagnostics, receipt_notes)?;
    let mut tombstone_notes = Vec::new();
    let tombstone_status = tombstone_status(store, execution, &scope, &mut tombstone_notes)?;
    extend_notes(&mut diagnostics, tombstone_notes)?;
    diagnostics.sort();
    diagnostics.dedup();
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
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::sweep::StoreResult<ApplyStatus, S> {
    let Some(apply_ref) = execution.apply_ref.as_deref() else {
        note(diagnostics, "retention-gc-audit-apply-missing")?;
        return Ok(ApplyStatus {
            decision: "missing".to_string(),
            plan_ref: execution.plan_ref.clone(),
        });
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
            note(diagnostics, text)?;
        }
    }
    Ok(ApplyStatus {
        decision: apply.decision,
        plan_ref: execution.plan_ref.clone().or(Some(apply.plan_ref)),
    })
}

fn plan_status<S: crate::port::Store + ?Sized>(
    store: &S,
    plan_ref: Option<&str>,
    scope: &Scope<'_>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::sweep::StoreResult<String, S> {
    let Some(reference) = plan_ref else {
        note(diagnostics, "retention-gc-audit-plan-missing")?;
        return Ok("missing".to_string());
    };
    let plan = crate::sweep::draft::read_gc_plan(store, reference)?;
    if plan.decision != "pass" {
        note(diagnostics, "retention-gc-audit-plan-not-pass")?;
    }
    let plan_scope: Scope<'_> = [
        plan.subsystem.as_str(),
        &plan.action,
        &plan.object_ref,
        &plan.object_kind,
        &plan.retention_class,
    ];
    if *scope != plan_scope {
        note(diagnostics, "retention-gc-audit-plan-scope-mismatch")?;
    }
    Ok(plan.decision)
}

fn receipt_status<S: crate::port::Store + ?Sized>(
    store: &S,
    execution: &crate::sweep::launch::GcExecutionGate,
    scope: &Scope<'_>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::sweep::StoreResult<String, S> {
    let Some(receipt_ref) = execution.retention_receipt_ref.as_deref() else {
        note(diagnostics, "retention-gc-audit-retention-receipt-missing")?;
        return Ok("missing".to_string());
    };
    let receipt = crate::holds::verdict::read_receipt(store, receipt_ref)?;
    if receipt.decision != "pass" {
        note(diagnostics, "retention-gc-audit-retention-receipt-not-pass")?;
    }
    let step: [&str; 4] = [
        receipt.action.as_str(),
        &receipt.object_ref,
        &receipt.object_kind,
        &receipt.retention_class,
    ];
    if !is_same_step_scope(scope, step) {
        note(diagnostics, "retention-gc-audit-retention-receipt-scope-mismatch")?;
    }
    Ok(receipt.decision)
}

fn tombstone_status<S: crate::port::Store + ?Sized>(
    store: &S,
    execution: &crate::sweep::launch::GcExecutionGate,
    scope: &Scope<'_>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::sweep::StoreResult<String, S> {
    let Some(tombstone_ref) = execution.tombstone_ref.as_deref() else {
        if is_destructive_action(&execution.action) {
            note(diagnostics, "retention-gc-audit-tombstone-missing")?;
            return Ok("missing".to_string());
        }
        return Ok("not-required".to_string());
    };
    let tombstone = crate::holds::verdict::read_tombstone(store, tombstone_ref)?;
    let step: [&str; 4] = [
        tombstone.action.as_str(),
        &tombstone.object_ref,
        &tombstone.object_kind,
        &tombstone.retention_class,
    ];
    if !is_same_step_scope(scope, step) {
        note(diagnostics, "retention-gc-audit-tombstone-scope-mismatch")?;
    }
    if execution
        .retention_receipt_ref
        .as_deref()
        .is_some_and(|receipt_ref| tombstone.receipt_ref != receipt_ref)
    {
        note(diagnostics, "retention-gc-audit-tombstone-receipt-mismatch")?;
    }
    Ok("present".to_string())
}
