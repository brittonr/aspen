//! Lifecycle transition records, receipts and trace events.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::graph::*;
use super::records::*;
use super::values::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The canonical `lifecycle-transition-v1` record of a validated transition input.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn transition_value(input: &TransitionInput) -> Result<PackedValue> {
    validate_transition_input(input)?;
    debug_assert!(!input.entity_id.trim().is_empty());
    debug_assert!(!input.cause.trim().is_empty());
    let label = molten_preserves_core::view::FieldLabel;
    Ok(record("lifecycle-transition-v1", vec![
        string(LIFECYCLE_TRANSITION_SCHEMA),
        entity_value(input.entity_kind, &input.entity_id),
        record("state", vec![
            molten_dataspace_core::datum::labelled_string(label("from"), input.from_state.as_str()),
            molten_dataspace_core::datum::labelled_string(label("to"), input.to_state.as_str()),
        ]),
        molten_dataspace_core::datum::labelled_string(label("action"), input.action.as_str()),
        molten_dataspace_core::datum::labelled_string(label("cause"), &input.cause),
        refs_field("policy", &input.policy_refs),
        refs_field("resources", &input.resource_refs),
        refs_field("evidence", &input.evidence_refs),
        record("supervisor", vec![optional_ref_value(input.supervisor_ref.as_deref())]),
        logical_step_field(input.logical_step),
        lifecycle_checks(),
    ]))
}

// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn transition_record(input: &TransitionInput) -> Result<TransitionRecord> {
    let value = transition_value(input)?;
    let transition_ref = canonical_hash(&value);
    Ok(TransitionRecord { transition_ref, value })
}

/// The `lifecycle-transition-v1` receipt: `pass` when the action matches the target state and the
/// edge is in the relation, `deny` with the diagnostics otherwise.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn transition_receipt(input: &TransitionInput) -> Result<TransitionReceipt> {
    let transition = transition_record(input)?;
    let diagnostics = transition_diagnostics(input);
    let decision = decision_for(&diagnostics, "pass");
    let value = transition_receipt_value(TransitionReceiptFields {
        transition_ref: &transition.transition_ref,
        decision,
        diagnostics: &diagnostics,
    });
    Ok(TransitionReceipt {
        receipt_ref: canonical_hash(&value),
        transition_ref: transition.transition_ref,
        decision: decision.to_owned(),
        diagnostics,
        value,
    })
}

pub(crate) struct TransitionReceiptFields<'a> {
    pub(crate) transition_ref: &'a str,
    pub(crate) decision: &'a str,
    pub(crate) diagnostics: &'a [String],
}

pub(crate) fn transition_receipt_value(input: TransitionReceiptFields<'_>) -> PackedValue {
    let label = molten_preserves_core::view::FieldLabel;
    record("lifecycle-transition-receipt-v1", vec![
        string(LIFECYCLE_TRANSITION_RECEIPT_SCHEMA),
        molten_dataspace_core::datum::labelled_string(label("transition"), input.transition_ref),
        molten_dataspace_core::datum::labelled_string(label("decision"), input.decision),
        record("diagnostics", vec![strings_sequence(input.diagnostics)]),
        lifecycle_checks(),
    ])
}

// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn trace_event(input: &TransitionInput) -> Result<TraceEvent> {
    let transition = transition_record(input)?;
    debug_assert!(!transition.transition_ref.is_empty());
    debug_assert!(!input.entity_id.trim().is_empty());
    let label = molten_preserves_core::view::FieldLabel;
    let value = record("lifecycle-trace-event-v1", vec![
        string(LIFECYCLE_TRACE_EVENT_SCHEMA),
        molten_dataspace_core::datum::labelled_string(label("transition"), &transition.transition_ref),
        entity_value(input.entity_kind, &input.entity_id),
        molten_dataspace_core::datum::labelled_string(label("action"), input.action.as_str()),
        molten_dataspace_core::datum::labelled_string(label("cause"), &input.cause),
        refs_field("policy", &input.policy_refs),
        logical_step_field(input.logical_step),
        lifecycle_checks(),
    ]);
    Ok(TraceEvent {
        event_ref: canonical_hash(&value),
        transition_ref: transition.transition_ref,
        entity_kind: input.entity_kind,
        entity_id: input.entity_id.clone(),
        action: input.action,
        cause: input.cause.clone(),
        policy_refs: input.policy_refs.clone(),
        value,
    })
}

/// The action-target and relation diagnostics of a transition, in that order.
pub fn transition_diagnostics(input: &TransitionInput) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(MAX_DIAGNOSTICS.min(2));
    if !action_matches_target(input.action, input.to_state) {
        diagnostics.push(format!(
            "action {} does not match target state {}",
            input.action.as_str(),
            input.to_state.as_str()
        ));
    }
    if !allowed_transition(input.from_state, input.to_state) {
        diagnostics.push(format!("invalid transition {} -> {}", input.from_state.as_str(), input.to_state.as_str()));
    }
    diagnostics
}

pub(crate) fn validate_transition_input(input: &TransitionInput) -> Result<()> {
    if input.entity_id.trim().is_empty() {
        return Err(denial("lifecycle entity id must be non-empty"));
    }
    if input.cause.trim().is_empty() {
        return Err(denial("lifecycle transition cause must be non-empty"));
    }
    validate_refs("policy", &input.policy_refs)?;
    validate_refs("resources", &input.resource_refs)?;
    validate_refs("evidence", &input.evidence_refs)?;
    if let Some(supervisor_ref) = &input.supervisor_ref {
        validate_content_ref(supervisor_ref)?;
    }
    Ok(())
}
