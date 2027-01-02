//! The apply, receipt, and tombstone checks behind an execution gate.

use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

const EXECUTION_DIAGNOSTICS: &str = "retention GC execution diagnostics";

/// The links an execution gate binds and its unsorted diagnostics.
#[derive(Debug, Default)]
pub struct ExecutionGateParts {
    pub plan_ref: Option<String>,
    pub recomputed_plan_ref: Option<String>,
    pub retention_receipt_ref: Option<String>,
    pub tombstone_ref: Option<String>,
    pub diagnostics: Vec<String>,
}

/// Reads the cited apply and the receipt and tombstone it binds; unreadable links become
/// diagnostics, and only bound violations fail the step.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn execution_gate_parts<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &crate::sweep::launch::GcExecutionGateInput<'_>,
) -> crate::sweep::StoreResult<ExecutionGateParts, S> {
    let mut parts = ExecutionGateParts::default();
    let Some(apply_ref) = input.apply_ref else {
        push_note(&mut parts.diagnostics, "retention-gc-execute-apply-missing", EXECUTION_DIAGNOSTICS)?;
        return Ok(parts);
    };
    require_ref(apply_ref, molten_preserves_core::view::FieldLabel("retention GC execution apply ref"))?;
    let apply = match crate::sweep::commit::read_gc_apply(store, apply_ref) {
        Ok(apply) => apply,
        Err(error) => {
            push_note(
                &mut parts.diagnostics,
                format!("retention-gc-execute-apply-unreadable:{error}"),
                EXECUTION_DIAGNOSTICS,
            )?;
            return Ok(parts);
        }
    };
    parts.plan_ref = Some(apply.plan_ref.clone());
    parts.recomputed_plan_ref = Some(apply.recomputed_plan_ref.clone());
    parts.retention_receipt_ref.clone_from(&apply.retention_receipt_ref);
    parts.tombstone_ref.clone_from(&apply.tombstone_ref);
    extend_bounded(&mut parts.diagnostics, apply_notes(input, &apply)?, MAX_DIAGNOSTICS, EXECUTION_DIAGNOSTICS)?;
    match apply.retention_receipt_ref.as_deref() {
        Some(receipt_ref) => extend_bounded(
            &mut parts.diagnostics,
            receipt_notes(store, input, receipt_ref)?,
            MAX_DIAGNOSTICS,
            EXECUTION_DIAGNOSTICS,
        )?,
        None => {
            push_note(&mut parts.diagnostics, "retention-gc-execute-retention-receipt-missing", EXECUTION_DIAGNOSTICS)?
        }
    }
    extend_bounded(
        &mut parts.diagnostics,
        tombstone_binding_notes(store, input, &apply)?,
        MAX_DIAGNOSTICS,
        EXECUTION_DIAGNOSTICS,
    )?;
    debug_assert!(parts.plan_ref.is_some());
    debug_assert!(parts.recomputed_plan_ref.is_some());
    Ok(parts)
}

fn apply_notes(
    input: &crate::sweep::launch::GcExecutionGateInput<'_>,
    apply: &crate::sweep::commit::GcApply,
) -> crate::failure::Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    if apply.decision != "pass" {
        push_note(&mut diagnostics, "retention-gc-execute-apply-not-pass", EXECUTION_DIAGNOSTICS)?;
        extend_bounded(&mut diagnostics, apply.diagnostics.clone(), MAX_DIAGNOSTICS, EXECUTION_DIAGNOSTICS)?;
    }
    if apply.plan_ref != apply.recomputed_plan_ref {
        push_note(&mut diagnostics, "retention-gc-execute-apply-plan-drift", EXECUTION_DIAGNOSTICS)?;
    }
    let has_action_mismatch = apply.subsystem != input.subsystem || apply.action != input.action;
    let has_object_mismatch = apply.object_ref != input.object_ref
        || apply.object_kind != input.object_kind
        || apply.retention_class != input.retention_class;
    if has_action_mismatch || has_object_mismatch {
        push_note(&mut diagnostics, "retention-gc-execute-apply-scope-mismatch", EXECUTION_DIAGNOSTICS)?;
    }
    Ok(diagnostics)
}

fn receipt_notes<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &crate::sweep::launch::GcExecutionGateInput<'_>,
    receipt_ref: &str,
) -> crate::failure::Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    let receipt = match crate::holds::verdict::read_receipt(store, receipt_ref) {
        Ok(receipt) => receipt,
        Err(error) => {
            push_note(
                &mut diagnostics,
                format!("retention-gc-execute-retention-receipt-unreadable:{error}"),
                EXECUTION_DIAGNOSTICS,
            )?;
            return Ok(diagnostics);
        }
    };
    if receipt.decision != "pass" {
        push_note(&mut diagnostics, "retention-gc-execute-retention-receipt-not-pass", EXECUTION_DIAGNOSTICS)?;
    }
    let has_object_mismatch = receipt.object_ref != input.object_ref || receipt.object_kind != input.object_kind;
    let has_scope_mismatch = receipt.retention_class != input.retention_class || receipt.action != input.action;
    if has_object_mismatch || has_scope_mismatch {
        push_note(&mut diagnostics, "retention-gc-execute-retention-receipt-scope-mismatch", EXECUTION_DIAGNOSTICS)?;
    }
    debug_assert!(receipt.decision == "pass" || !diagnostics.is_empty());
    debug_assert!(!(has_object_mismatch || has_scope_mismatch) || !diagnostics.is_empty());
    Ok(diagnostics)
}

fn tombstone_binding_notes<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &crate::sweep::launch::GcExecutionGateInput<'_>,
    apply: &crate::sweep::commit::GcApply,
) -> crate::failure::Result<Vec<String>> {
    let Some(tombstone_ref) = apply.tombstone_ref.as_deref() else {
        let mut diagnostics = Vec::new();
        if is_destructive_action(input.action) {
            push_note(&mut diagnostics, "retention-gc-execute-tombstone-missing", EXECUTION_DIAGNOSTICS)?;
        }
        return Ok(diagnostics);
    };
    tombstone_notes(store, input, tombstone_ref, apply.retention_receipt_ref.as_deref())
}

fn tombstone_notes<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &crate::sweep::launch::GcExecutionGateInput<'_>,
    tombstone_ref: &str,
    receipt_ref: Option<&str>,
) -> crate::failure::Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    let tombstone = match crate::holds::verdict::read_tombstone(store, tombstone_ref) {
        Ok(tombstone) => tombstone,
        Err(error) => {
            push_note(
                &mut diagnostics,
                format!("retention-gc-execute-tombstone-unreadable:{error}"),
                EXECUTION_DIAGNOSTICS,
            )?;
            return Ok(diagnostics);
        }
    };
    let has_object_mismatch = tombstone.object_ref != input.object_ref || tombstone.object_kind != input.object_kind;
    let has_scope_mismatch = tombstone.retention_class != input.retention_class || tombstone.action != input.action;
    if has_object_mismatch || has_scope_mismatch {
        push_note(&mut diagnostics, "retention-gc-execute-tombstone-scope-mismatch", EXECUTION_DIAGNOSTICS)?;
    }
    if receipt_ref.is_some_and(|expected| tombstone.receipt_ref != expected) {
        push_note(&mut diagnostics, "retention-gc-execute-tombstone-receipt-mismatch", EXECUTION_DIAGNOSTICS)?;
    }
    debug_assert!(!(has_object_mismatch || has_scope_mismatch) || !diagnostics.is_empty());
    debug_assert!(!tombstone.object_ref.is_empty());
    Ok(diagnostics)
}
