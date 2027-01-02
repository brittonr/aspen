//! The retention evaluation: whether an action on an object passes, with its receipt and, for a
//! passing destructive action, its tombstone.

use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationInput<'a> {
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub requester_ref: &'a str,
    pub is_reference_index_complete: bool,
    pub retained_refs: &'a [String],
    pub remote_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub has_delete_authority: bool,
    pub has_remote_gc_clearance: bool,
}

/// The evaluation the shell persists: the receipt, then the tombstone when present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluation {
    pub receipt: crate::holds::verdict::Receipt,
    pub index: crate::holds::reach::ReferenceIndex,
    pub tombstone: Option<crate::holds::verdict::Tombstone>,
}

type StoreResult<T, S> = crate::failure::Result<T, crate::failure::PortError<<S as crate::port::Store>::Error>>;

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn evaluate<S: crate::port::Store + ?Sized>(store: &S, input: &EvaluationInput<'_>) -> StoreResult<Evaluation, S> {
    validate_evaluation_input(input)?;
    let index = crate::holds::reach::reference_index_for_object(store, &crate::holds::reach::IndexQuery {
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retained_refs: input.retained_refs,
        remote_refs: input.remote_refs,
        is_complete: input.is_reference_index_complete,
    })?;
    let diagnostics = evaluation_diagnostics(input, &index)?;
    let is_pass = diagnostics.is_empty();
    let receipt = crate::holds::verdict::build_receipt(crate::holds::verdict::ReceiptBuildInput {
        decision: pass_or_deny(is_pass),
        action: input.action,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        requester_ref: input.requester_ref,
        index_ref: &index.index_ref,
        pin_refs: &index.pin_refs,
        retained_refs: input.retained_refs,
        remote_refs: input.remote_refs,
        policy_refs: input.policy_refs,
        evidence_refs: input.evidence_refs,
        tombstone_ref: None,
        diagnostics: &diagnostics,
    })?;
    if !(is_pass && is_destructive_action(input.action)) {
        return Ok(Evaluation {
            receipt,
            index,
            tombstone: None,
        });
    }
    let tombstone = crate::holds::verdict::build_tombstone(crate::holds::verdict::TombstoneBuildInput {
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        receipt_ref: &receipt.receipt_ref,
        policy_refs: input.policy_refs,
        evidence_refs: input.evidence_refs,
    })?;
    debug_assert!(is_pass && is_destructive_action(input.action));
    debug_assert_eq!(tombstone.receipt_ref, receipt.receipt_ref);
    Ok(Evaluation {
        receipt,
        index,
        tombstone: Some(tombstone),
    })
}

/// The denial reasons of an evaluation, in the order the receipt lists them.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn evaluation_diagnostics(
    input: &EvaluationInput<'_>,
    index: &crate::holds::reach::ReferenceIndex,
) -> crate::failure::Result<Vec<String>> {
    let is_destructive = is_destructive_action(input.action);
    let notes = [
        (!input.is_reference_index_complete, "incomplete-reference-proof"),
        (!index.pin_refs.is_empty(), "active-pins-present"),
        (!input.retained_refs.is_empty(), "retained-dependencies-present"),
        (input.policy_refs.is_empty(), "retention-policy-missing"),
        (is_destructive && input.evidence_refs.is_empty(), "retention-evidence-missing"),
        (is_destructive && !input.has_delete_authority, "delete-authority-missing"),
        (
            is_destructive && !input.remote_refs.is_empty() && !input.has_remote_gc_clearance,
            "remote-cache-refs-present",
        ),
        (input.retention_class == CLASS_LEGAL_HOLD && is_destructive, "legal-hold-class-not-deletable"),
        (
            input.retention_class == CLASS_PRIVATE_SECRET_REF && input.action == ACTION_COMPACT,
            "private-secret-ref-compaction-denied",
        ),
    ];
    let mut diagnostics = Vec::new();
    for (is_active, note) in notes {
        if is_active {
            push_note(&mut diagnostics, note, "retention diagnostics")?;
        }
    }
    debug_assert!(diagnostics.len() <= notes.len());
    debug_assert!(input.is_reference_index_complete || !diagnostics.is_empty());
    Ok(diagnostics)
}

fn validate_evaluation_input(input: &EvaluationInput<'_>) -> crate::failure::Result<()> {
    validate_class(input.retention_class)?;
    validate_action(input.action)?;
    require_ref(input.object_ref, molten_preserves_core::view::FieldLabel("retention object ref"))?;
    validate_name(input.object_kind, molten_preserves_core::view::FieldLabel("retention object kind"))?;
    require_ref(input.requester_ref, molten_preserves_core::view::FieldLabel("retention requester ref"))?;
    validate_refs(input.policy_refs, "retention policy ref")?;
    validate_refs(input.evidence_refs, "retention evidence ref")?;
    validate_refs(input.retained_refs, "retention retained ref")?;
    validate_refs(input.remote_refs, "retention remote ref")
}
