//! Promise predicates: state transitions, pipeline forwarding and promise use.

use alloc::collections::*;

use molten_preserves_core::build::*;

use super::attestation::*;
use super::eventual::*;
use super::sets::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const PROMISE_STATE_PREDICATE: &str = "molten.trellis-runtime.promise-state.v1";
const PROMISE_PIPELINE_PREDICATE: &str = "molten.trellis-runtime.promise-pipeline.v1";
const PROMISE_USE_PREDICATE: &str = "molten.trellis-runtime.promise-use.v1";
const PROMISE_STATE_CHECKS: &[&str] = &[
    "bounded-promise-state-machine",
    "terminal-state-immutability",
    "resolved-value-ref-canonical",
    "causal-failure-refs-canonical",
    "cancel-timeout-reason-required",
];
const PROMISE_PIPELINE_CHECKS: &[&str] = &[
    "bounded-promise-pipeline-queue",
    "pending-source-allows-forwarding",
    "terminal-source-cleans-pipeline",
    "deterministic-forwarding-order",
    "pipeline-target-refs-canonical",
];
const PROMISE_USE_CHECKS: &[&str] = &[
    "promise-use-ref-canonical",
    "resolved-value-use-requires-resolution",
    "pending-pipeline-use-requires-proof",
    "terminal-promise-use-fails-closed",
];

pub fn evaluate_promise_state_transition(
    before: &RuntimePromiseState,
    after: &RuntimePromiseState,
) -> PromiseStateResult {
    let mut diagnostics = validate_promise_shape(before, "before");
    diagnostics.extend(validate_promise_shape(after, "after"));
    if before.promise_id != after.promise_id {
        diagnostics.push("promise-id-mismatch".to_string());
    }
    if before.status.is_terminal() && before != after {
        diagnostics.push("terminal-promise-state-changed".to_string());
    }
    let is_pending_pair =
        before.status == RuntimePromiseStatus::Pending && after.status == RuntimePromiseStatus::Pending;
    if is_pending_pair && before != after {
        diagnostics.push("pending-promise-mutated-without-resolution".to_string());
    }
    let (before_ref, after_ref) = (before.promise_ref(), after.promise_ref());
    let label = molten_preserves_core::view::FieldLabel;
    let input_value = record("runtime-predicate-promise-state-input-v1", vec![
        ref_record(label("before-ref"), &before_ref),
        ref_record(label("after-ref"), &after_ref),
        before.to_value(),
        after.to_value(),
    ]);
    debug_assert!(!before_ref.is_empty());
    debug_assert!(!after_ref.is_empty());
    RuntimePredicateResult::from_diagnostics(PredicateResultInput {
        predicate: PROMISE_STATE_PREDICATE,
        input_value,
        state_refs: vec![before_ref, after_ref],
        checks: PROMISE_STATE_CHECKS,
        diagnostics,
    })
}

pub fn evaluate_promise_pipeline(state: &RuntimePromisePipelineState) -> PromisePipelineResult {
    let diagnostics = validate_promise_pipeline(state);
    let (pipeline_ref, source_ref) = (state.pipeline_ref(), state.source.promise_ref());
    let label = molten_preserves_core::view::FieldLabel;
    let input_value = record("runtime-predicate-promise-pipeline-input-v1", vec![
        ref_record(label("pipeline-ref"), &pipeline_ref),
        ref_record(label("source-promise-ref"), &source_ref),
        state.to_value(),
    ]);
    RuntimePredicateResult::from_diagnostics(PredicateResultInput {
        predicate: PROMISE_PIPELINE_PREDICATE,
        input_value,
        state_refs: vec![pipeline_ref, source_ref],
        checks: PROMISE_PIPELINE_CHECKS,
        diagnostics,
    })
}

// r[impl molten.vat_ref_state_proof.promise_lifecycle]
pub fn evaluate_promise_use(state: &RuntimePromiseUseState) -> PromiseUseResult {
    let diagnostics = validate_promise_use(state);
    let (use_ref, source_ref) = (state.use_ref(), state.source.promise_ref());
    let label = molten_preserves_core::view::FieldLabel;
    let input_value = record("runtime-predicate-promise-use-input-v1", vec![
        ref_record(label("use-ref"), &use_ref),
        ref_record(label("source-promise-ref"), &source_ref),
        state.to_value(),
    ]);
    let mut state_refs = canonical_state_refs(use_ref, []);
    state_refs.push(source_ref);
    if is_canonical_ref(&state.dependent_call_ref) {
        state_refs.push(state.dependent_call_ref.clone());
    }
    debug_assert!(state_refs.len() >= 2);
    debug_assert!(!PROMISE_USE_CHECKS.is_empty());
    RuntimePredicateResult::from_diagnostics(PredicateResultInput {
        predicate: PROMISE_USE_PREDICATE,
        input_value,
        state_refs,
        checks: PROMISE_USE_CHECKS,
        diagnostics,
    })
}

fn validate_promise_pipeline(state: &RuntimePromisePipelineState) -> Vec<String> {
    let mut diagnostics = validate_promise_shape(&state.source, "source");
    if state.max_queue == 0 && !state.entries.is_empty() {
        diagnostics.push("pipeline-queue-nonempty-with-zero-bound".to_string());
    }
    if u64::try_from(state.entries.len()).map_or(true, |count| count > state.max_queue) {
        diagnostics.push("pipeline-queue-bound-exceeded".to_string());
    }
    if state.source.status.is_terminal() && !state.entries.is_empty() {
        diagnostics.push("terminal-promise-pipeline-not-cleaned".to_string());
    }
    let mut previous_sequence = None;
    let mut seen_sequences = BTreeSet::new();
    let mut has_duplicate_sequence = false;
    let mut has_order_violation = false;
    let mut has_empty_operation = false;
    for entry in &state.entries {
        if !seen_sequences.insert(entry.sequence) {
            has_duplicate_sequence = true;
        }
        if previous_sequence.is_some_and(|previous| entry.sequence <= previous) {
            has_order_violation = true;
        }
        previous_sequence = Some(entry.sequence);
        if entry.operation.is_empty() {
            has_empty_operation = true;
        }
        diagnostics
            .extend(noncanonical_diagnostic(&entry.target_ref, DiagnosticCode("pipeline-target-ref-noncanonical")));
    }
    if has_duplicate_sequence {
        diagnostics.push("pipeline-forwarding-sequence-duplicate".to_string());
    }
    if has_order_violation {
        diagnostics.push("pipeline-forwarding-order-violation".to_string());
    }
    if has_empty_operation {
        diagnostics.push("pipeline-operation-empty".to_string());
    }
    debug_assert!(seen_sequences.len() <= state.entries.len());
    debug_assert_eq!(has_duplicate_sequence, seen_sequences.len() < state.entries.len());
    normalized(diagnostics)
}

fn validate_promise_use(state: &RuntimePromiseUseState) -> Vec<String> {
    let mut diagnostics = validate_promise_shape(&state.source, "source");
    diagnostics.extend(noncanonical_diagnostic(
        &state.dependent_call_ref,
        DiagnosticCode("promise-use-dependent-call-ref-noncanonical"),
    ));
    if let Some(admitted_resolution_ref) = state.admitted_resolution_ref.as_deref() {
        diagnostics.extend(noncanonical_diagnostic(
            admitted_resolution_ref,
            DiagnosticCode("promise-use-resolution-ref-noncanonical"),
        ));
    }
    if let Some(admitted_pipeline_ref) = state.admitted_pipeline_ref.as_deref() {
        diagnostics.extend(noncanonical_diagnostic(
            admitted_pipeline_ref,
            DiagnosticCode("promise-use-pipeline-ref-noncanonical"),
        ));
    }
    diagnostics.extend(match state.use_kind {
        RuntimePromiseUseKind::ResolvedValue => validate_resolved_promise_use(state),
        RuntimePromiseUseKind::PipelineForward => validate_pipeline_promise_use(state),
    });
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    debug_assert!(matches!(
        state.use_kind,
        RuntimePromiseUseKind::ResolvedValue | RuntimePromiseUseKind::PipelineForward
    ));
    normalized(diagnostics)
}

fn validate_resolved_promise_use(state: &RuntimePromiseUseState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(3);
    if state.source.status != RuntimePromiseStatus::Resolved {
        diagnostics.push("promise-use-requires-resolved-source".to_string());
    }
    match (state.source.value_ref.as_deref(), state.admitted_resolution_ref.as_deref()) {
        (Some(value_ref), Some(admitted_ref)) if value_ref == admitted_ref => {}
        (Some(_), Some(_)) => diagnostics.push("promise-use-resolution-ref-mismatch".to_string()),
        (None, Some(_)) => diagnostics.push("promise-use-resolution-without-value".to_string()),
        (Some(_) | None, None) => diagnostics.push("promise-use-resolution-proof-missing".to_string()),
    }
    if state.admitted_pipeline_ref.is_some() {
        diagnostics.push("promise-use-resolution-has-pipeline-proof".to_string());
    }
    diagnostics
}

fn validate_pipeline_promise_use(state: &RuntimePromiseUseState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(3);
    if state.source.status != RuntimePromiseStatus::Pending {
        diagnostics.push("promise-pipeline-forward-requires-pending-source".to_string());
    }
    if state.admitted_resolution_ref.is_some() {
        diagnostics.push("promise-pipeline-forward-has-resolution-proof".to_string());
    }
    if state.admitted_pipeline_ref.is_none() {
        diagnostics.push("promise-use-pipeline-proof-missing".to_string());
    }
    diagnostics
}

pub(crate) fn validate_promise_shape(state: &RuntimePromiseState, label: &str) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if state.promise_id.is_empty() {
        diagnostics.push(format!("{label}-promise-id-empty"));
    }
    match state.status {
        RuntimePromiseStatus::Pending => {
            if state.value_ref.is_some() || state.reason.is_some() || !state.caused_by.is_empty() {
                diagnostics.push(format!("{label}-pending-promise-has-terminal-data"));
            }
        }
        RuntimePromiseStatus::Resolved => diagnostics.extend(validate_resolved_shape(state, label)),
        RuntimePromiseStatus::Broken => {
            if state.value_ref.is_some() {
                diagnostics.push(format!("{label}-broken-promise-has-value"));
            }
            if state.reason.as_deref().is_none_or(str::is_empty) {
                diagnostics.push(format!("{label}-broken-reason-missing"));
            }
            diagnostics.extend(validate_sorted_content_refs(
                &state.caused_by,
                molten_preserves_core::view::RecordField {
                    record: label,
                    field: "causal-failure",
                },
            ));
        }
        RuntimePromiseStatus::Cancelled | RuntimePromiseStatus::TimedOut => {
            if state.value_ref.is_some() || !state.caused_by.is_empty() {
                diagnostics.push(format!("{label}-cancel-timeout-has-resolution-data"));
            }
            if state.reason.as_deref().is_none_or(str::is_empty) {
                diagnostics.push(format!("{label}-cancel-timeout-reason-missing"));
            }
        }
    }
    debug_assert!(!label.is_empty());
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    diagnostics
}

fn validate_resolved_shape(state: &RuntimePromiseState, label: &str) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(2);
    if !state.caused_by.is_empty() || state.reason.is_some() {
        diagnostics.push(format!("{label}-resolved-promise-has-failure-data"));
    }
    match state.value_ref.as_deref() {
        Some(value_ref) if is_canonical_ref(value_ref) => {}
        Some(_) => diagnostics.push(format!("{label}-resolved-value-ref-noncanonical")),
        None => diagnostics.push(format!("{label}-resolved-value-ref-missing")),
    }
    diagnostics
}
