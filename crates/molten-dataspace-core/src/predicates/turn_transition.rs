//! The turn commit/rollback predicate: the expected snapshot delta and its receipt input.

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::refs_sequence;
use molten_preserves_core::build::sequence;
use molten_preserves_core::build::string;
use molten_preserves_core::model::PackedValue;

use super::PredicateDecision;
use super::TurnOutcome;
use super::receipt::ReceiptInput;
use super::receipt::RuntimePredicateReceipt;
use super::receipt::build_receipt;
use super::receipt::ref_record;
use crate::dataspace::RuntimeSnapshot;
use crate::turn::PendingTurn;
use crate::turn::RuntimeEvent;
use crate::turn::RuntimeFacetState;
use crate::turn::TurnAction;

const TURN_COMMIT_ROLLBACK_PREDICATE: &str = "molten.trellis-runtime.turn-commit-rollback.v1";
const TURN_TRANSITION_CHECKS: &[&str] = &[
    "trellis-bounded-turn-delta",
    "pending-actions-invisible-before-commit",
    "atomic-commit",
    "rollback-preserves-committed-state",
    "turn-event-refs-bound",
];

fn action_summary_value(action: &TurnAction) -> PackedValue {
    match action {
        TurnAction::Send(message) => record("turn-action-send-v1", vec![message.to_value()]),
        TurnAction::Observe(observer) => record("turn-action-observe-v1", vec![observer.to_value()]),
        TurnAction::Assert(assertion) => record("turn-action-assert-v1", vec![assertion.to_value()]),
        TurnAction::Retract(assertion) => record("turn-action-retract-v1", vec![assertion.to_value()]),
        TurnAction::RemoveObserver(observer) => record("turn-action-remove-observer-v1", vec![observer.to_value()]),
        TurnAction::FacetCreate(facet) => record("turn-action-facet-create-v1", vec![facet.to_value()]),
        TurnAction::FacetStop(facet_id) => record("turn-action-facet-stop-v1", vec![string(facet_id)]),
    }
}

fn turn_event_refs_value(turn: &PendingTurn) -> PackedValue {
    let event_refs: Vec<String> = turn.events.iter().map(RuntimeEvent::event_ref).collect();
    record("event-refs", vec![refs_sequence(&event_refs)])
}

fn turn_transition_input_value(
    before: &RuntimeSnapshot,
    turn: &PendingTurn,
    after: &RuntimeSnapshot,
    outcome: TurnOutcome,
) -> PackedValue {
    record("runtime-predicate-turn-transition-input-v1", vec![
        ref_record("before-ref", &before.snapshot_ref()),
        ref_record("after-ref", &after.snapshot_ref()),
        string(outcome.as_str()),
        sequence(turn.actions.iter().map(action_summary_value).collect()),
        turn_event_refs_value(turn),
    ])
}

// r[impl molten.runtime_state_machine_proof.turn_predicate_receipts]
pub fn turn_transition_input_ref(
    before: &RuntimeSnapshot,
    turn: &PendingTurn,
    after: &RuntimeSnapshot,
    outcome: TurnOutcome,
) -> String {
    canonical_hash(&turn_transition_input_value(before, turn, after, outcome))
}

fn apply_action(after: &mut RuntimeSnapshot, action: &TurnAction) {
    match action {
        TurnAction::Send(message) => {
            after.messages.insert(message.clone());
        }
        TurnAction::Observe(observer) => {
            after.observers.insert(observer.clone());
        }
        TurnAction::Assert(assertion) => {
            after.assertions.insert(assertion.clone());
        }
        TurnAction::Retract(assertion) => {
            after.assertions.remove(assertion);
        }
        TurnAction::RemoveObserver(observer) => {
            after.observers.remove(observer);
        }
        TurnAction::FacetCreate(facet) => {
            after.facets.insert(facet.facet_id.clone(), facet.clone());
        }
        TurnAction::FacetStop(facet_id) => stop_facet(after, facet_id),
    }
}

fn stop_facet(after: &mut RuntimeSnapshot, facet_id: &str) {
    if let Some(facet) = after.facets.get_mut(facet_id) {
        facet.state = RuntimeFacetState::Stopped;
    }
    after.assertions.retain(|assertion| assertion.facet.as_deref() != Some(facet_id));
    after.observers.retain(|observer| observer.facet.as_deref() != Some(facet_id));
}

// r[impl molten.runtime_state_machine_proof.turn_commit_delta]
pub fn committed_turn_snapshot(before: &RuntimeSnapshot, turn: &PendingTurn) -> RuntimeSnapshot {
    let mut after = before.clone();
    for action in &turn.actions {
        apply_action(&mut after, action);
    }
    after
}

// r[impl molten.runtime_state_machine_proof.turn_rollback_no_mutation]
pub fn rolled_back_turn_snapshot(before: &RuntimeSnapshot) -> RuntimeSnapshot {
    before.clone()
}

pub fn expected_turn_snapshot(before: &RuntimeSnapshot, turn: &PendingTurn, outcome: TurnOutcome) -> RuntimeSnapshot {
    match outcome {
        TurnOutcome::Committed => committed_turn_snapshot(before, turn),
        TurnOutcome::RolledBack | TurnOutcome::Denied | TurnOutcome::Failed => rolled_back_turn_snapshot(before),
    }
}

pub fn evaluate_turn_transition(
    before: &RuntimeSnapshot,
    turn: &PendingTurn,
    after: &RuntimeSnapshot,
    outcome: TurnOutcome,
) -> RuntimePredicateReceipt {
    let expected = expected_turn_snapshot(before, turn, outcome);
    let (decision, diagnostics) = if expected == *after {
        (PredicateDecision::Pass, Vec::new())
    } else {
        (PredicateDecision::Deny, vec!["turn-transition-state-mismatch".to_string()])
    };
    build_receipt(ReceiptInput {
        predicate: TURN_COMMIT_ROLLBACK_PREDICATE,
        input_value: turn_transition_input_value(before, turn, after, outcome),
        decision,
        state_refs: vec![before.snapshot_ref(), after.snapshot_ref()],
        checks: TURN_TRANSITION_CHECKS,
        diagnostics,
    })
}
