//! Turn-failure rollback receipts over `PendingTurn` and scope-cleanup receipts over
//! `RuntimeScopeCleanup`.

use molten_dataspace_core::dataspace::*;
use molten_dataspace_core::journal::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::denial::*;
use crate::phases::records::*;
use crate::phases::values::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The receipt of a failed turn: `pass` when rollback restored the before state, with the staged
/// actions it discarded and the one-shot effects it could not undo.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn turn_failure_receipt(input: &TurnFailureInput<'_>) -> Result<TurnFailureReceipt> {
    validate_turn_failure_input(input)?;
    let before_ref = input.before.snapshot_ref();
    let after_ref = input.after_rollback.snapshot_ref();
    let pending_turn = pending_turn_value(input.pending_turn);
    let pending_turn_ref = canonical_hash(&pending_turn);
    let discarded_action_refs = pending_action_refs(input.pending_turn);
    let mut diagnostics = Vec::with_capacity(MAX_DIAGNOSTICS.min(2));
    if before_ref != after_ref {
        diagnostics.push("rollback state differs from before state".to_owned());
    }
    let decision = decision_for(&diagnostics, "pass");
    let label = molten_preserves_core::view::FieldLabel;
    let mut fields = vec![
        string(LIFECYCLE_TURN_FAILURE_SCHEMA),
        entity_value(input.entity_kind, input.entity_id),
        molten_dataspace_core::datum::labelled_string(label("failure-kind"), input.failure_kind.as_str()),
        molten_dataspace_core::datum::labelled_string(label("cause"), input.cause),
        molten_dataspace_core::datum::labelled_string(label("before-state-ref"), &before_ref),
        molten_dataspace_core::datum::labelled_string(label("after-rollback-state-ref"), &after_ref),
        molten_dataspace_core::datum::labelled_string(label("pending-turn-ref"), &pending_turn_ref),
        record("pending-turn", vec![pending_turn]),
        refs_field("discarded-actions", &discarded_action_refs),
        refs_field("vat-deltas-discarded", input.vat_delta_refs),
        refs_field("one-shot-effects", input.one_shot_effect_refs),
        refs_field("policy", input.policy_refs),
        refs_field("evidence", input.evidence_refs),
    ];
    fields.extend(receipt_trailer(decision, &diagnostics, input.logical_step));
    let value = record("lifecycle-turn-failure-v1", fields);
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!pending_turn_ref.is_empty());
    Ok(TurnFailureReceipt {
        receipt_ref: canonical_hash(&value),
        decision: decision.to_owned(),
        diagnostics,
        value,
    })
}

/// The receipt of a scope cleanup: `deny` when refs were reported but state did not change, or
/// when the cleaned actor is not the lifecycle entity.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn scope_cleanup_receipt(input: &ScopeCleanupInput<'_>) -> Result<ScopeCleanupReceipt> {
    validate_scope_cleanup_input(input)?;
    let before_ref = input.before.snapshot_ref();
    let after_ref = input.after_cleanup.snapshot_ref();
    let mut diagnostics = Vec::with_capacity(MAX_DIAGNOSTICS.min(2));
    if before_ref == after_ref && cleanup_removed_anything(input.cleanup) {
        diagnostics.push("cleanup refs were reported but state did not change".to_owned());
    }
    if input.cleanup.actor != input.entity_id {
        diagnostics.push("cleanup actor does not match lifecycle entity".to_owned());
    }
    let decision = decision_for(&diagnostics, "pass");
    let label = molten_preserves_core::view::FieldLabel;
    let mut fields = vec![
        string(LIFECYCLE_SCOPE_CLEANUP_SCHEMA),
        entity_value(input.entity_kind, input.entity_id),
        molten_dataspace_core::datum::labelled_string(label("cause"), input.cause),
        molten_dataspace_core::datum::labelled_string(label("before-state-ref"), &before_ref),
        molten_dataspace_core::datum::labelled_string(label("after-cleanup-state-ref"), &after_ref),
        refs_field("retracted-assertions", &input.cleanup.assertion_refs),
        refs_field("retracted-subscriptions", &input.cleanup.observer_refs),
        refs_field("dropped-messages", &input.cleanup.message_refs),
        refs_field("released-live-refs", input.live_ref_refs),
        refs_field("released-resources", input.resource_refs),
        refs_field("evidence", input.evidence_refs),
    ];
    fields.extend(receipt_trailer(decision, &diagnostics, input.logical_step));
    let value = record("lifecycle-scope-cleanup-v1", fields);
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!before_ref.is_empty());
    Ok(ScopeCleanupReceipt {
        receipt_ref: canonical_hash(&value),
        decision: decision.to_owned(),
        diagnostics,
        value,
    })
}

fn validate_turn_failure_input(input: &TurnFailureInput<'_>) -> Result<()> {
    if input.entity_id.trim().is_empty() {
        return Err(denial("turn failure entity id must be non-empty"));
    }
    if input.cause.trim().is_empty() {
        return Err(denial("turn failure cause must be non-empty"));
    }
    validate_refs("vat delta", input.vat_delta_refs)?;
    validate_refs("one-shot effect", input.one_shot_effect_refs)?;
    validate_refs("policy", input.policy_refs)?;
    validate_refs("evidence", input.evidence_refs)
}

fn validate_scope_cleanup_input(input: &ScopeCleanupInput<'_>) -> Result<()> {
    if input.entity_id.trim().is_empty() {
        return Err(denial("scope cleanup entity id must be non-empty"));
    }
    if input.cause.trim().is_empty() {
        return Err(denial("scope cleanup cause must be non-empty"));
    }
    validate_refs("assertion", &input.cleanup.assertion_refs)?;
    validate_refs("subscription", &input.cleanup.observer_refs)?;
    validate_refs("message", &input.cleanup.message_refs)?;
    validate_refs("live ref", input.live_ref_refs)?;
    validate_refs("resource", input.resource_refs)?;
    validate_refs("evidence", input.evidence_refs)
}

fn cleanup_removed_anything(cleanup: &RuntimeScopeCleanup) -> bool {
    !cleanup.assertion_refs.is_empty() || !cleanup.observer_refs.is_empty() || !cleanup.message_refs.is_empty()
}

fn pending_turn_value(turn: &PendingTurn) -> PackedValue {
    record("runtime-pending-turn-v1", vec![sequence(turn.actions().iter().map(turn_action_value).collect())])
}

fn pending_action_refs(turn: &PendingTurn) -> Vec<String> {
    let mut refs: Vec<String> =
        turn.actions().iter().map(|action| canonical_hash(&turn_action_value(action))).collect();
    refs.sort();
    refs
}

fn turn_action_value(action: &TurnAction) -> PackedValue {
    match action {
        TurnAction::Send(message) => record("runtime-turn-action-send-v1", vec![message.to_value()]),
        TurnAction::Observe(observer) => record("runtime-turn-action-observe-v1", vec![observer.to_value()]),
        TurnAction::Assert(assertion) => record("runtime-turn-action-assert-v1", vec![assertion.to_value()]),
        TurnAction::Retract(assertion) => record("runtime-turn-action-retract-v1", vec![assertion.to_value()]),
        TurnAction::RemoveObserver(observer) => {
            record("runtime-turn-action-remove-observer-v1", vec![observer.to_value()])
        }
        TurnAction::FacetCreate(facet) => record("runtime-turn-action-facet-create-v1", vec![facet.to_value()]),
        TurnAction::FacetStop(facet_id) => record("runtime-turn-action-facet-stop-v1", vec![string(facet_id)]),
    }
}
