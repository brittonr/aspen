//! The actormap transaction predicate: object-set deltas under commit and rollback.

use alloc::collections::*;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::attestation::*;
use super::sets::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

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

pub type ActormapTransactionResult = RuntimePredicateResult;

pub fn evaluate_actormap_transaction(state: &RuntimeActormapTransactionState) -> ActormapTransactionResult {
    let diagnostics = validate_actormap_transaction(state);
    let transaction_ref = state.transaction_ref();
    let input_value = keyed_input(KeyedInput {
        label: "runtime-predicate-actormap-transaction-input-v1",
        key_label: "transaction-ref",
        key: &transaction_ref,
        state: state.to_value(),
    });
    RuntimePredicateResult::from_diagnostics(PredicateResultInput {
        predicate: ACTORMAP_TRANSACTION_PREDICATE,
        input_value,
        state_refs: vec![transaction_ref],
        checks: ACTORMAP_CHECKS,
        diagnostics,
    })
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
        diagnostics.extend(validate_sorted_content_refs(refs, molten_preserves_core::view::RecordField {
            record: "actormap",
            field,
        }));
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
    diagnostics.extend(match state.outcome {
        RuntimeActormapTransactionOutcome::Committed => validate_commit(&sets),
        RuntimeActormapTransactionOutcome::RolledBack => validate_rollback(&sets),
    });
    debug_assert!(sets.before.len() <= state.before_object_refs.len());
    debug_assert!(sets.after.len() <= state.after_object_refs.len());
    normalized(diagnostics)
}

fn validate_commit(sets: &ObjectSets<'_>) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(6);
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
    debug_assert!(diagnostics.len() <= 6);
    debug_assert!(expected_after.len() >= sets.spawned.len());
    diagnostics
}

fn validate_rollback(sets: &ObjectSets<'_>) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(3);
    if sets.before != sets.after {
        diagnostics.push("actormap-rollback-state-changed".to_string());
    }
    if has_set_intersection(&sets.spawned, &sets.visible) {
        diagnostics.push("spawned-object-visible-after-rollback".to_string());
    }
    if has_set_intersection(&sets.spawned, &sets.used) {
        diagnostics.push("spawned-object-used-after-rollback".to_string());
    }
    diagnostics
}
