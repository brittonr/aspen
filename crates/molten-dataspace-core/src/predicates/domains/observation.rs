//! Dataspace predicates: assertion visibility, pattern matching and initial observe delivery.

use alloc::collections::*;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::attestation::*;
use super::*;
use crate::dataspace::*;
use crate::datum::*;
use crate::denial::*;
use crate::journal::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const ASSERTION_VISIBILITY_PREDICATE: &str = "molten.trellis-runtime.assertion-visibility.v1";
const PRESERVES_PATTERN_PREDICATE: &str = "molten.trellis-runtime.preserves-pattern.v1";
const OBSERVE_DELIVERY_PREDICATE: &str = "molten.trellis-runtime.observe-delivery.v1";
const VISIBILITY_CHECKS: &[&str] = &[
    "trellis-bounded-owner-set",
    "canonical-assertion-dedup",
    "live-owner-filter",
    "visibility-after-final-retraction",
];
const PATTERN_CHECKS: &[&str] = &[
    "bounded-preserves-pattern-subset",
    "deterministic-binding-order",
    "canonical-value-refs",
];
const DELIVERY_CHECKS: &[&str] = &[
    "trellis-bounded-current-assertion-set",
    "observe-pattern-match",
    "deterministic-delivery-order",
    "matching-retraction-propagation-boundary",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssertionVisibilityResult {
    pub is_visible: bool,
    pub visible_owner_refs: Vec<String>,
    pub receipt: RuntimePredicateReceipt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternMatchResult {
    pub is_match: bool,
    pub bindings: PatternBindings,
    pub receipt: RuntimePredicateReceipt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObserveDeliveryResult {
    pub delivered_assertion_refs: Vec<String>,
    pub receipt: RuntimePredicateReceipt,
}

pub fn evaluate_assertion_visibility(
    snapshot: &RuntimeSnapshot,
    assertion_value: &RuntimeValue,
    live_owner_ids: &BTreeSet<String>,
) -> AssertionVisibilityResult {
    let mut visible_owner_refs: Vec<String> = snapshot
        .assertions
        .iter()
        .filter(|assertion| assertion.value == *assertion_value && live_owner_ids.contains(&assertion.actor))
        .map(|assertion| assertion.assertion_ref())
        .collect();
    visible_owner_refs.sort();
    let owners: Vec<&String> = live_owner_ids.iter().collect();
    let input_value = record("runtime-predicate-assertion-visibility-input-v1", vec![
        ref_record(molten_preserves_core::view::FieldLabel("snapshot-ref"), &snapshot.snapshot_ref()),
        ref_record(molten_preserves_core::view::FieldLabel("assertion-value-ref"), assertion_value.value_ref()),
        refs_sequence(&owners),
    ]);
    let receipt = build_receipt(ReceiptInput {
        predicate: ASSERTION_VISIBILITY_PREDICATE,
        input_value,
        decision: PredicateDecision::Pass,
        state_refs: vec![snapshot.snapshot_ref()],
        checks: VISIBILITY_CHECKS,
        diagnostics: Vec::new(),
    });
    debug_assert!(visible_owner_refs.len() <= snapshot.assertions.len());
    debug_assert_eq!(receipt.decision, PredicateDecision::Pass);
    AssertionVisibilityResult {
        is_visible: !visible_owner_refs.is_empty(),
        visible_owner_refs,
        receipt,
    }
}

/// Evaluate a pattern match. A pattern that cannot be evaluated denies, with the shell rendering
/// of the denial as the receipt diagnostic; the diagnostic is part of the receipt's identity.
pub fn evaluate_pattern_match(pattern: &RuntimePattern, value: &RuntimeValue) -> PatternMatchResult {
    // r[impl molten.preserves_boundary_codegen.pattern_ast]
    let (is_match, bindings, diagnostics) = match pattern.matches_value(value) {
        Ok((is_match, bindings)) => (is_match, bindings, Vec::new()),
        Err(error) => (false, Vec::new(), vec![error.shell_display()]),
    };
    let decision = if is_match && diagnostics.is_empty() {
        PredicateDecision::Pass
    } else {
        PredicateDecision::Deny
    };
    let input_value: PackedValue = record("runtime-predicate-pattern-input-v1", vec![
        pattern.to_value(),
        value.as_packed().clone(),
        ref_record(molten_preserves_core::view::FieldLabel("value-ref"), value.value_ref()),
    ]);
    let receipt = build_receipt(ReceiptInput {
        predicate: PRESERVES_PATTERN_PREDICATE,
        input_value,
        decision,
        state_refs: vec![pattern.pattern_ref(), value.value_ref().to_string()],
        checks: PATTERN_CHECKS,
        diagnostics,
    });
    debug_assert_eq!(receipt.decision == PredicateDecision::Pass, is_match);
    debug_assert!(!receipt.receipt_ref.is_empty());
    PatternMatchResult {
        is_match,
        bindings,
        receipt,
    }
}

pub fn evaluate_observe_initial_delivery(
    snapshot: &RuntimeSnapshot,
    observer: &RuntimeObserver,
) -> Result<ObserveDeliveryResult> {
    let pattern = RuntimePattern::from_observe_value(&observer.pattern)?;
    let mut delivered_assertion_refs = Vec::with_capacity(snapshot.assertions.len());
    for assertion in &snapshot.assertions {
        // r[impl molten.preserves_boundary_codegen.pattern_routing]
        if pattern.matches_value(&assertion.value)?.0 {
            delivered_assertion_refs.push(assertion.assertion_ref());
        }
    }
    delivered_assertion_refs.sort();
    let input_value = record("runtime-predicate-observe-delivery-input-v1", vec![
        ref_record(molten_preserves_core::view::FieldLabel("snapshot-ref"), &snapshot.snapshot_ref()),
        observer.to_value(),
        refs_sequence(&delivered_assertion_refs),
    ]);
    let receipt = build_receipt(ReceiptInput {
        predicate: OBSERVE_DELIVERY_PREDICATE,
        input_value,
        decision: PredicateDecision::Pass,
        state_refs: vec![snapshot.snapshot_ref(), observer.observer_ref()],
        checks: DELIVERY_CHECKS,
        diagnostics: Vec::new(),
    });
    debug_assert!(delivered_assertion_refs.len() <= snapshot.assertions.len());
    debug_assert_eq!(receipt.decision, PredicateDecision::Pass);
    Ok(ObserveDeliveryResult {
        delivered_assertion_refs,
        receipt,
    })
}
