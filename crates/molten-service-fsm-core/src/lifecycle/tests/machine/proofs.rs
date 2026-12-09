//! Reachability, terminal cleanup and denial-diagnostic proofs over the lifecycle relation.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[test]
fn lifecycle_reachability_from_declared_covers_expected_paths() {
    // r[verify molten.lifecycle_state_machine_proof.reachability]
    let reachable = reachable_lifecycle_states(State::Declared);
    for state in lifecycle_states() {
        assert!(reachable.contains(state), "state must be reachable: {}", state.as_str());
        assert!(lifecycle_state_reachable(State::Declared, *state));
    }

    assert_path_passes(&[State::Declared, State::Spawning, State::Starting, State::Ready]);
    assert_path_passes(&[
        State::Declared,
        State::Spawning,
        State::Starting,
        State::Ready,
        State::Degraded,
        State::Stopping,
        State::Stopped,
        State::Cleaned,
    ]);
    assert_path_passes(&[
        State::Declared,
        State::Spawning,
        State::Starting,
        State::Ready,
        State::Failed,
        State::Restarting,
        State::Starting,
    ]);
    assert_eq!(reachable_lifecycle_states(State::Cleaned), vec![State::Cleaned]);
    assert!(!lifecycle_state_reachable(State::Cleaned, State::Declared));
}

#[test]
fn forbidden_lifecycle_shortcuts_deny() {
    // r[verify molten.lifecycle_state_machine_proof.reachability]
    assert_transition_denies(State::Declared, State::Ready);
    assert_transition_denies(State::Ready, State::Cleaned);
}

#[test]
fn cleaned_state_has_no_outgoing_passing_transition() {
    // r[verify molten.lifecycle_state_machine_proof.terminal_cleanup]
    assert!(lifecycle_successor_states(State::Cleaned).is_empty());
    for to_state in lifecycle_states() {
        assert_transition_denies(State::Cleaned, *to_state);
    }
}

#[test]
fn terminal_and_cleanup_boundary_successors_are_closed() {
    // r[verify molten.lifecycle_state_machine_proof.terminal_cleanup]
    assert_eq!(lifecycle_successor_states(State::Stopped), vec![State::Cleaned]);
    assert_eq!(lifecycle_successor_states(State::Failed), vec![State::Restarting, State::Cleaned]);
    assert_eq!(lifecycle_successor_states(State::Restarting), vec![State::Starting, State::Cleaned]);

    assert_transition_denies(State::Stopped, State::Starting);
    assert_transition_denies(State::Failed, State::Ready);
    assert_transition_denies(State::Restarting, State::Ready);
}

#[test]
fn lifecycle_valid_transition_diagnostics_are_empty_and_receipts_pass() {
    // r[verify molten.lifecycle_state_machine_proof.denial_diagnostics]
    // r[verify molten.lifecycle_state_machine_proof.denial_receipt_binding]
    for transition in allowed_transition_relation() {
        let input = matrix_transition_input(
            transition.from_state,
            transition.to_state,
            matching_action_for_target(transition.to_state),
        );
        let diagnostics = transition_diagnostics(&input);
        let receipt = transition_receipt(&input).expect("valid receipt");

        assert!(diagnostics.is_empty());
        assert_eq!(receipt.decision, "pass");
        assert!(receipt.diagnostics.is_empty());
    }
}

#[test]
fn lifecycle_denial_diagnostics_are_stable_for_invalid_edges_and_action_mismatches() {
    // r[verify molten.lifecycle_state_machine_proof.denial_diagnostics]
    let invalid_edge = matrix_transition_input(State::Declared, State::Ready, matching_action_for_target(State::Ready));
    let invalid_edge_receipt = transition_receipt(&invalid_edge).expect("invalid edge receipt");
    assert_eq!(invalid_edge_receipt.decision, "deny");
    assert_eq!(invalid_edge_receipt.diagnostics, vec!["invalid transition declared -> ready".to_owned()]);

    let action_mismatch =
        matrix_transition_input(State::Declared, State::Spawning, mismatched_action_for_target(State::Spawning));
    let action_mismatch_receipt = transition_receipt(&action_mismatch).expect("action mismatch receipt");
    assert_eq!(action_mismatch_receipt.decision, "deny");
    assert_eq!(action_mismatch_receipt.diagnostics, vec![
        "action start does not match target state spawning".to_owned()
    ]);
}

#[test]
fn lifecycle_combined_denial_diagnostics_keep_order_and_receipt_refs_stable() {
    // r[verify molten.lifecycle_state_machine_proof.denial_diagnostics]
    // r[verify molten.lifecycle_state_machine_proof.denial_receipt_binding]
    let input = matrix_transition_input(State::Declared, State::Cleaned, Action::Start);
    let first = transition_receipt(&input).expect("first denial receipt");
    let second = transition_receipt(&input).expect("second denial receipt");

    assert_eq!(first.decision, "deny");
    assert_eq!(first.diagnostics, vec![
        "action start does not match target state cleaned".to_owned(),
        "invalid transition declared -> cleaned".to_owned(),
    ]);
    assert_eq!(first, second);
    assert!(first.transition_ref.starts_with("blake3:"));
}

#[test]
fn lifecycle_malformed_transition_inputs_fail_closed_before_receipts() {
    // r[verify molten.lifecycle_state_machine_proof.denial_receipt_binding]
    let mut empty_entity = matrix_transition_input(State::Declared, State::Spawning, Action::Spawn);
    empty_entity.entity_id = " ".to_owned();
    assert_error_contains(
        transition_receipt(&empty_entity).expect_err("empty entity id denied"),
        "lifecycle entity id must be non-empty",
    );

    let mut empty_cause = matrix_transition_input(State::Declared, State::Spawning, Action::Spawn);
    empty_cause.cause.clear();
    assert_error_contains(
        transition_receipt(&empty_cause).expect_err("empty cause denied"),
        "lifecycle transition cause must be non-empty",
    );

    let mut malformed_ref = matrix_transition_input(State::Declared, State::Spawning, Action::Spawn);
    malformed_ref.policy_refs = vec!["not-a-content-ref".to_owned()];
    assert_error_contains(
        transition_receipt(&malformed_ref).expect_err("malformed ref denied"),
        "content ref must start with blake3:",
    );

    let mut malformed_supervisor = matrix_transition_input(State::Declared, State::Spawning, Action::Spawn);
    malformed_supervisor.supervisor_ref = Some("blake3:short".to_owned());
    assert_error_contains(
        transition_receipt(&malformed_supervisor).expect_err("malformed supervisor denied"),
        ", got blake3:short",
    );
}
