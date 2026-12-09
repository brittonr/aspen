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

fn note(
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
    text: impl Into<String>,
) -> crate::failure::Result<()> {
    push_note(diagnostics, text, EXECUTION_DIAGNOSTICS)
}

fn extend_notes(
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
    notes: Vec<String>,
) -> crate::failure::Result<()> {
    extend_bounded(diagnostics, notes, MAX_DIAGNOSTICS, EXECUTION_DIAGNOSTICS)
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
        note(&mut parts.diagnostics, "retention-gc-execute-apply-missing")?;
        return Ok(parts);
    };
    require_ref(apply_ref, "retention GC execution apply ref")?;
    let apply = match crate::sweep::commit::read_gc_apply(store, apply_ref) {
        Ok(apply) => apply,
        Err(error) => {
            note(&mut parts.diagnostics, format!("retention-gc-execute-apply-unreadable:{error}"))?;
            return Ok(parts);
        }
    };
    parts.plan_ref = Some(apply.plan_ref.clone());
    parts.recomputed_plan_ref = Some(apply.recomputed_plan_ref.clone());
    parts.retention_receipt_ref.clone_from(&apply.retention_receipt_ref);
    parts.tombstone_ref.clone_from(&apply.tombstone_ref);
    extend_notes(&mut parts.diagnostics, apply_notes(input, &apply)?)?;
    match apply.retention_receipt_ref.as_deref() {
        Some(receipt_ref) => extend_notes(&mut parts.diagnostics, receipt_notes(store, input, receipt_ref)?)?,
        None => note(&mut parts.diagnostics, "retention-gc-execute-retention-receipt-missing")?,
    }
    extend_notes(&mut parts.diagnostics, tombstone_binding_notes(store, input, &apply)?)?;
    Ok(parts)
}

fn apply_notes(
    input: &crate::sweep::launch::GcExecutionGateInput<'_>,
    apply: &crate::sweep::commit::GcApply,
) -> crate::failure::Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    if apply.decision != "pass" {
        note(&mut diagnostics, "retention-gc-execute-apply-not-pass")?;
        extend_notes(&mut diagnostics, apply.diagnostics.clone())?;
    }
    if apply.plan_ref != apply.recomputed_plan_ref {
        note(&mut diagnostics, "retention-gc-execute-apply-plan-drift")?;
    }
    if apply.subsystem != input.subsystem
        || apply.action != input.action
        || apply.object_ref != input.object_ref
        || apply.object_kind != input.object_kind
        || apply.retention_class != input.retention_class
    {
        note(&mut diagnostics, "retention-gc-execute-apply-scope-mismatch")?;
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
            note(&mut diagnostics, format!("retention-gc-execute-retention-receipt-unreadable:{error}"))?;
            return Ok(diagnostics);
        }
    };
    if receipt.decision != "pass" {
        note(&mut diagnostics, "retention-gc-execute-retention-receipt-not-pass")?;
    }
    if receipt.object_ref != input.object_ref
        || receipt.object_kind != input.object_kind
        || receipt.retention_class != input.retention_class
        || receipt.action != input.action
    {
        note(&mut diagnostics, "retention-gc-execute-retention-receipt-scope-mismatch")?;
    }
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
            note(&mut diagnostics, "retention-gc-execute-tombstone-missing")?;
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
            note(&mut diagnostics, format!("retention-gc-execute-tombstone-unreadable:{error}"))?;
            return Ok(diagnostics);
        }
    };
    if tombstone.object_ref != input.object_ref
        || tombstone.object_kind != input.object_kind
        || tombstone.retention_class != input.retention_class
        || tombstone.action != input.action
    {
        note(&mut diagnostics, "retention-gc-execute-tombstone-scope-mismatch")?;
    }
    if receipt_ref.is_some_and(|expected| tombstone.receipt_ref != expected) {
        note(&mut diagnostics, "retention-gc-execute-tombstone-receipt-mismatch")?;
    }
    Ok(diagnostics)
}
