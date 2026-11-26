//! The actormap transaction predicate: object-set deltas under commit and rollback.

use alloc::collections::BTreeSet;

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::string;
use molten_preserves_core::model::PackedValue;

use super::RuntimeActormapTransactionOutcome;
use super::receipt::ReceiptInput;
use super::receipt::RuntimePredicateReceipt;
use super::receipt::build_receipt;
use super::receipt::decision_for;
use super::receipt::keyed_input;
use super::receipt::ref_list_value;
use super::sets::has_set_intersection;
use super::sets::is_subset;
use super::sets::normalized;
use super::sets::string_set;
use super::sets::validate_sorted_content_refs;

const ACTORMAP_TRANSACTION_PREDICATE: &str = "molten.trellis-runtime.actormap-transaction.v1";
const ACTORMAP_CHECKS: &[&str] = &[
    "actormap-refs-canonical",
    "actormap-delta-commit",
    "actormap-rollback-preserves-state",
    "spawned-object-visibility-after-commit",
    "removed-object-invalidation",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeActormapTransactionState {
    pub outcome: RuntimeActormapTransactionOutcome,
    pub before_object_refs: Vec<String>,
    pub after_object_refs: Vec<String>,
    pub spawned_object_refs: Vec<String>,
    pub removed_object_refs: Vec<String>,
    pub visible_object_refs: Vec<String>,
    pub used_object_refs: Vec<String>,
}

impl RuntimeActormapTransactionState {
    pub fn transaction_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    fn to_value(&self) -> PackedValue {
        record("runtime-actormap-transaction-state-v1", vec![
            string(self.outcome.as_str()),
            ref_list_value("before-object-refs", &self.before_object_refs),
            ref_list_value("after-object-refs", &self.after_object_refs),
            ref_list_value("spawned-object-refs", &self.spawned_object_refs),
            ref_list_value("removed-object-refs", &self.removed_object_refs),
            ref_list_value("visible-object-refs", &self.visible_object_refs),
            ref_list_value("used-object-refs", &self.used_object_refs),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActormapTransactionResult {
    pub is_allowed: bool,
    pub receipt: RuntimePredicateReceipt,
}

pub fn evaluate_actormap_transaction(state: &RuntimeActormapTransactionState) -> ActormapTransactionResult {
    let diagnostics = validate_actormap_transaction(state);
    let transaction_ref = state.transaction_ref();
    let input_value = keyed_input(
        "runtime-predicate-actormap-transaction-input-v1",
        "transaction-ref",
        &transaction_ref,
        state.to_value(),
    );
    let is_allowed = diagnostics.is_empty();
    let receipt = build_receipt(ReceiptInput {
        predicate: ACTORMAP_TRANSACTION_PREDICATE,
        input_value,
        decision: decision_for(&diagnostics),
        state_refs: vec![transaction_ref],
        checks: ACTORMAP_CHECKS,
        diagnostics,
    });
    ActormapTransactionResult { is_allowed, receipt }
}

/// The object-ref sets of one transaction.
struct ObjectSets<'a> {
    before: BTreeSet<&'a str>,
    after: BTreeSet<&'a str>,
    spawned: BTreeSet<&'a str>,
    removed: BTreeSet<&'a str>,
    visible: BTreeSet<&'a str>,
    used: BTreeSet<&'a str>,
}

fn validate_actormap_transaction(state: &RuntimeActormapTransactionState) -> Vec<String> {
    let lists = [
        (&state.before_object_refs, "before-object"),
        (&state.after_object_refs, "after-object"),
        (&state.spawned_object_refs, "spawned-object"),
        (&state.removed_object_refs, "removed-object"),
        (&state.visible_object_refs, "visible-object"),
        (&state.used_object_refs, "used-object"),
    ];
    let mut diagnostics = Vec::with_capacity(24);
    for (refs, field) in lists {
        diagnostics.extend(validate_sorted_content_refs(refs, "actormap", field));
    }
    let sets = ObjectSets {
        before: string_set(&state.before_object_refs),
        after: string_set(&state.after_object_refs),
        spawned: string_set(&state.spawned_object_refs),
        removed: string_set(&state.removed_object_refs),
        visible: string_set(&state.visible_object_refs),
        used: string_set(&state.used_object_refs),
    };
    if has_set_intersection(&sets.spawned, &sets.before) {
        diagnostics.push("spawned-object-already-existed".to_string());
    }
    if !is_subset(&sets.removed, &sets.before) {
        diagnostics.push("removed-object-missing-before".to_string());
    }
    match state.outcome {
        RuntimeActormapTransactionOutcome::Committed => validate_commit(&sets, &mut diagnostics),
        RuntimeActormapTransactionOutcome::RolledBack => validate_rollback(&sets, &mut diagnostics),
    }
    normalized(diagnostics)
}

fn validate_commit(sets: &ObjectSets<'_>, diagnostics: &mut Vec<String>) {
    let expected_after: BTreeSet<&str> =
        sets.before.difference(&sets.removed).copied().chain(sets.spawned.iter().copied()).collect();
    if expected_after != sets.after {
        diagnostics.push("actormap-commit-delta-mismatch".to_string());
    }
    if !is_subset(&sets.spawned, &sets.after) {
        diagnostics.push("spawned-object-missing-after-commit".to_string());
    }
    if !is_subset(&sets.spawned, &sets.visible) {
        diagnostics.push("spawned-object-not-visible-after-commit".to_string());
    }
    if has_set_intersection(&sets.removed, &sets.after) {
        diagnostics.push("removed-object-present-after-commit".to_string());
    }
    if has_set_intersection(&sets.removed, &sets.visible) {
        diagnostics.push("removed-object-visible-after-commit".to_string());
    }
    if has_set_intersection(&sets.removed, &sets.used) {
        diagnostics.push("removed-object-used-after-removal".to_string());
    }
}

fn validate_rollback(sets: &ObjectSets<'_>, diagnostics: &mut Vec<String>) {
    if sets.before != sets.after {
        diagnostics.push("actormap-rollback-state-changed".to_string());
    }
    if has_set_intersection(&sets.spawned, &sets.visible) {
        diagnostics.push("spawned-object-visible-after-rollback".to_string());
    }
    if has_set_intersection(&sets.spawned, &sets.used) {
        diagnostics.push("spawned-object-used-after-rollback".to_string());
    }
}
