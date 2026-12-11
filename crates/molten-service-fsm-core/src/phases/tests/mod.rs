//! Lifecycle kernel tests: rollback and cleanup receipts, the transition relation and its proofs,
//! receipt determinism and validation, supervision, probes and restarts, the service-state
//! projection, service demand admission, and the shell parity refs.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod backoff;
mod dataspace;
mod machine;
mod parity;
mod startup;
mod supervision;
mod union;

use super::*;

pub(super) const MATRIX_ENTITY_ID: &str = "matrix-entity";
pub(super) const MATRIX_CAUSE: &str = "matrix-proof";
pub(super) const MATRIX_LOGICAL_STEP: u64 = 13;
const PATH_EDGE_WINDOW: usize = 2;

pub(super) fn content_ref_from_bytes(bytes: &[u8]) -> String {
    molten_preserves_core::build::content_ref_from_bytes(bytes)
}

pub(super) fn matrix_transition_input(from_state: State, to_state: State, action: Action) -> TransitionInput {
    TransitionInput {
        entity_kind: EntityKind::Service,
        entity_id: MATRIX_ENTITY_ID.to_owned(),
        from_state,
        to_state,
        action,
        cause: MATRIX_CAUSE.to_owned(),
        policy_refs: Vec::new(),
        resource_refs: Vec::new(),
        evidence_refs: Vec::new(),
        supervisor_ref: None,
        logical_step: MATRIX_LOGICAL_STEP,
    }
}

pub(super) fn matching_action_for_target(to_state: State) -> Action {
    action_target_relation()
        .iter()
        .find(|target| target.to_state == to_state)
        .map_or(Action::SupervisorDecision, |target| target.action)
}

pub(super) fn mismatched_action_for_target(to_state: State) -> Action {
    lifecycle_actions()
        .iter()
        .copied()
        .find(|action| *action != Action::SupervisorDecision && !action_matches_target(*action, to_state))
        .expect("finite action set contains at least one mismatched action for every state")
}

pub(super) fn contains_diagnostic(receipt: &TransitionReceipt, expected: &str) -> bool {
    receipt.diagnostics.iter().any(|diagnostic| diagnostic == expected)
}

pub(super) fn assert_path_passes(path: &[State]) {
    for pair in path.windows(PATH_EDGE_WINDOW) {
        let from_state = pair[0];
        let to_state = pair[1];
        let input = matrix_transition_input(from_state, to_state, matching_action_for_target(to_state));
        let receipt = transition_receipt(&input).expect("path receipt");

        assert_eq!(receipt.decision, "pass");
        assert!(receipt.diagnostics.is_empty());
    }
}

pub(super) fn assert_transition_denies(from_state: State, to_state: State) {
    let input = matrix_transition_input(from_state, to_state, Action::SupervisorDecision);
    let receipt = transition_receipt(&input).expect("denial receipt");
    let expected = format!("invalid transition {} -> {}", from_state.as_str(), to_state.as_str());

    assert_eq!(receipt.decision, "deny");
    assert!(contains_diagnostic(&receipt, &expected));
}

pub(super) fn assert_error_contains(error: crate::denial::ServiceFsmError, expected: &str) {
    assert!(error.to_string().contains(expected), "expected error to contain {expected:?}, got {error}");
}

pub(super) fn deterministic_lifecycle_input() -> TransitionInput {
    let mut input = matrix_transition_input(State::Ready, State::Failed, Action::Fail);
    input.policy_refs = vec![content_ref_from_bytes(b"determinism-policy")];
    input.resource_refs = vec![content_ref_from_bytes(b"determinism-resource")];
    input.evidence_refs = vec![content_ref_from_bytes(b"determinism-evidence")];
    input.supervisor_ref = Some(content_ref_from_bytes(b"determinism-supervisor"));
    input
}
