//! The apply verdict: the stored plan against its recomputation and the normal admission, and
//! the retention evaluation that only a clean pair earns.

use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

const APPLY_DIAGNOSTICS: &str = "retention GC apply diagnostics";

/// The evaluation an apply binds (only when the plan, its recomputation, and the admission all
/// passed) and the apply's sorted, deduplicated diagnostics.
pub struct ApplyOutcome {
    pub evaluation: Option<crate::holds::judge::Evaluation>,
    pub diagnostics: Vec<String>,
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn apply_outcome<S: crate::port::Store + ?Sized>(
    store: &S,
    original: &crate::sweep::draft::GcPlan,
    recomputed: &crate::sweep::draft::GcPlan,
    admission: &crate::screen::gatekeeper::DestructiveAdmission,
) -> crate::sweep::StoreResult<ApplyOutcome, S> {
    let diagnostics = apply_diagnostics(original, recomputed, admission)?;
    if diagnostics.is_empty() {
        return apply_success_outcome(store, original, admission);
    }
    Ok(ApplyOutcome {
        evaluation: None,
        diagnostics,
    })
}

fn append_apply_diagnostic(
    mut notes: Vec<String>,
    note: &str,
    details: &[String],
) -> crate::failure::Result<Vec<String>> {
    push_bounded(&mut notes, note.to_string(), MAX_DIAGNOSTICS, APPLY_DIAGNOSTICS)?;
    extend_bounded(&mut notes, details.iter().cloned(), MAX_DIAGNOSTICS, APPLY_DIAGNOSTICS)?;
    Ok(notes)
}

fn apply_diagnostics(
    original: &crate::sweep::draft::GcPlan,
    recomputed: &crate::sweep::draft::GcPlan,
    admission: &crate::screen::gatekeeper::DestructiveAdmission,
) -> crate::failure::Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    if original.decision != "pass" {
        diagnostics = append_apply_diagnostic(diagnostics, "retention-gc-apply-plan-not-pass", &original.diagnostics)?;
    }
    if recomputed.plan_ref != original.plan_ref {
        diagnostics = append_apply_diagnostic(diagnostics, "retention-gc-apply-plan-drift", &[])?;
    }
    if recomputed.decision != "pass" {
        diagnostics = append_apply_diagnostic(
            diagnostics,
            "retention-gc-apply-recomputed-plan-not-pass",
            &recomputed.diagnostics,
        )?;
    }
    if admission.decision != "pass" {
        diagnostics =
            append_apply_diagnostic(diagnostics, "retention-gc-apply-admission-not-pass", &admission.diagnostics)?;
    }
    diagnostics.sort();
    diagnostics.dedup();
    debug_assert!(original.decision == "pass" || !diagnostics.is_empty());
    debug_assert!(admission.decision == "pass" || !diagnostics.is_empty());
    Ok(diagnostics)
}

fn apply_success_outcome<S: crate::port::Store + ?Sized>(
    store: &S,
    original: &crate::sweep::draft::GcPlan,
    admission: &crate::screen::gatekeeper::DestructiveAdmission,
) -> crate::sweep::StoreResult<ApplyOutcome, S> {
    let evidence = &original.evidence;
    let requester_ref =
        crate::screen::dossier::destructive_requester_ref(evidence, "retention-gc-apply-missing-requester")?;
    let evaluation = crate::holds::judge::evaluate(store, &crate::holds::judge::EvaluationInput {
        object_ref: &original.object_ref,
        object_kind: &original.object_kind,
        retention_class: &original.retention_class,
        action: &original.action,
        requester_ref: &requester_ref,
        is_reference_index_complete: evidence.is_reference_index_complete,
        retained_refs: &evidence.retained_refs,
        remote_refs: &evidence.remote_refs,
        policy_refs: &evidence.policy_refs,
        evidence_refs: &evidence.evidence_refs,
        has_delete_authority: admission.has_delete_authority,
        has_remote_gc_clearance: admission.has_remote_gc_clearance,
    })?;
    let mut diagnostics = Vec::new();
    if evaluation.receipt.decision != "pass" {
        diagnostics = append_apply_diagnostic(
            diagnostics,
            "retention-gc-apply-retention-receipt-not-pass",
            &evaluation.receipt.diagnostics,
        )?;
    }
    diagnostics.sort();
    diagnostics.dedup();
    debug_assert!(evaluation.receipt.decision == "pass" || !diagnostics.is_empty());
    debug_assert_eq!(evaluation.receipt.object_ref, original.object_ref);
    Ok(ApplyOutcome {
        evaluation: Some(evaluation),
        diagnostics,
    })
}
