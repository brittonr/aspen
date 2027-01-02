//! Predicate receipts and the value helpers predicate inputs share.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::vocabulary::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const PREDICATE_ENGINE: &str = "trellis-bounded-local";

/// The canonical receipt of one predicate evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimePredicateReceipt {
    pub receipt_ref: String,
    pub predicate: String,
    pub input_ref: String,
    pub decision: PredicateDecision,
    pub state_refs: Vec<String>,
    pub checks: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// The shared allow/deny decision and canonical receipt of one bounded runtime predicate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimePredicateResult {
    pub is_allowed: bool,
    pub receipt: RuntimePredicateReceipt,
}

/// What a predicate evaluated, before its receipt is sealed.
pub(crate) struct ReceiptInput {
    pub(crate) predicate: &'static str,
    pub(crate) input_value: PackedValue,
    pub(crate) decision: PredicateDecision,
    pub(crate) state_refs: Vec<String>,
    pub(crate) checks: &'static [&'static str],
    pub(crate) diagnostics: Vec<String>,
}

/// What an allow/deny predicate evaluated, before its result and receipt are sealed.
pub(crate) struct PredicateResultInput {
    pub(crate) predicate: &'static str,
    pub(crate) input_value: PackedValue,
    pub(crate) state_refs: Vec<String>,
    pub(crate) checks: &'static [&'static str],
    pub(crate) diagnostics: Vec<String>,
}

impl RuntimePredicateResult {
    pub(crate) fn from_diagnostics(input: PredicateResultInput) -> Self {
        let is_allowed = input.diagnostics.is_empty();
        let receipt = build_receipt(ReceiptInput {
            predicate: input.predicate,
            input_value: input.input_value,
            decision: decision_for(&input.diagnostics),
            state_refs: input.state_refs,
            checks: input.checks,
            diagnostics: input.diagnostics,
        });
        Self { is_allowed, receipt }
    }
}

pub(crate) fn build_receipt(input: ReceiptInput) -> RuntimePredicateReceipt {
    let input_ref = canonical_hash(&input.input_value);
    let checks: Vec<String> = input.checks.iter().map(|check| (*check).to_string()).collect();
    let value = record("runtime-predicate-receipt-v1", vec![
        string(molten_preserves_core::schema::RUNTIME_PREDICATE_RECEIPT_SCHEMA),
        string(input.predicate),
        string(PREDICATE_ENGINE),
        record("input-ref", vec![string(&input_ref)]),
        string(input.decision.as_str()),
        refs_sequence(&input.state_refs),
        refs_sequence(&checks),
        refs_sequence(&input.diagnostics),
    ]);
    let receipt_ref = canonical_hash(&value);
    debug_assert!(!input_ref.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    RuntimePredicateReceipt {
        receipt_ref,
        predicate: input.predicate.to_string(),
        input_ref,
        decision: input.decision,
        state_refs: input.state_refs,
        checks,
        diagnostics: input.diagnostics,
        value,
    }
}

/// Pass when no diagnostic was raised.
fn decision_for(diagnostics: &[String]) -> PredicateDecision {
    if diagnostics.is_empty() {
        PredicateDecision::Pass
    } else {
        PredicateDecision::Deny
    }
}

/// `<{label} "...">` naming one ref.
pub(crate) fn ref_record(label: molten_preserves_core::view::FieldLabel<'_>, reference: &str) -> PackedValue {
    crate::datum::labelled_string(label, reference)
}

/// `<{label} ["..." ...]>`.
pub(crate) fn ref_list_value(label: &str, refs: &[String]) -> PackedValue {
    record(label, vec![refs_sequence(refs)])
}

/// `<{label} "...">` when present, `<{label}>` when absent.
pub(crate) fn optional_ref_record(label: &str, reference: Option<&str>) -> PackedValue {
    match reference {
        Some(reference) => ref_record(molten_preserves_core::view::FieldLabel(label), reference),
        None => record(label, Vec::new()),
    }
}

/// `<some "...">` or `<none>`.
pub(crate) fn optional_string_value(value: Option<&str>) -> PackedValue {
    match value {
        Some(value) => ref_record(molten_preserves_core::view::FieldLabel("some"), value),
        None => record("none", Vec::new()),
    }
}

/// Fields for [`keyed_input`].
pub(crate) struct KeyedInput<'a> {
    pub(crate) label: &'a str,
    pub(crate) key_label: &'a str,
    pub(crate) key: &'a str,
    pub(crate) state: PackedValue,
}

/// `<{label} "blake3:...">` for a ref computed from the state, followed by the state value.
pub(crate) fn keyed_input(input: KeyedInput<'_>) -> PackedValue {
    record(input.label, vec![
        ref_record(molten_preserves_core::view::FieldLabel(input.key_label), input.key),
        input.state,
    ])
}

/// The state refs of a receipt: the keyed ref, then each candidate that is a canonical ref.
pub(crate) fn canonical_state_refs<'a>(key: String, candidates: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut state_refs = vec![key];
    let canonical = candidates
        .into_iter()
        .filter(|reference| molten_preserves_core::identity::validate_ref(reference).is_ok());
    state_refs.extend(canonical.map(str::to_string));
    state_refs
}
