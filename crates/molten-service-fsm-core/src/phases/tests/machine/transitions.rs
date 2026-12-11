//! Transition receipts over the relation table and action-target matrix.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn transition_receipt_passes_valid_spawn() {
    let policy_ref = content_ref_from_bytes(b"policy");
    let evidence_ref = content_ref_from_bytes(b"evidence");
    let input = TransitionInput {
        entity_kind: EntityKind::Actor,
        entity_id: "actor-1".to_owned(),
        from_state: State::Declared,
        to_state: State::Spawning,
        action: Action::Spawn,
        cause: "operator-request".to_owned(),
        policy_refs: vec![policy_ref],
        resource_refs: Vec::new(),
        evidence_refs: vec![evidence_ref],
        supervisor_ref: None,
        logical_step: 1,
    };

    let receipt = transition_receipt(&input).expect("receipt");

    assert_eq!(receipt.decision, "pass");
    assert!(receipt.diagnostics.is_empty());
    assert!(receipt.receipt_ref.starts_with("blake3:"));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn transition_receipt_denies_impossible_jump() {
    let input = TransitionInput {
        entity_kind: EntityKind::Service,
        entity_id: "svc".to_owned(),
        from_state: State::Declared,
        to_state: State::Ready,
        action: Action::Ready,
        cause: "bad-adapter".to_owned(),
        policy_refs: Vec::new(),
        resource_refs: Vec::new(),
        evidence_refs: Vec::new(),
        supervisor_ref: None,
        logical_step: 2,
    };

    let receipt = transition_receipt(&input).expect("receipt");

    assert_eq!(receipt.decision, "deny");
    assert_eq!(receipt.diagnostics, vec!["invalid transition declared -> ready".to_owned()]);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn refs_must_be_sorted_and_canonical() {
    let mut refs = vec![content_ref_from_bytes(b"z"), content_ref_from_bytes(b"a")];
    refs.sort();
    refs.reverse();
    let mut input = matrix_transition_input(State::Declared, State::Spawning, Action::Spawn);
    input.entity_kind = EntityKind::Vat;
    input.policy_refs = refs;

    let error = transition_receipt(&input).expect_err("unsorted refs fail");
    assert!(error.to_string().contains("policy refs must be sorted and unique"));

    input.policy_refs = vec![content_ref_from_bytes(b"a"); 2];
    let error = transition_receipt(&input).expect_err("duplicate refs fail");
    assert!(error.to_string().contains("policy refs must be sorted and unique"));
}

#[test]
fn lifecycle_transition_relation_table_is_unique_and_exposes_finite_sets() {
    // r[verify molten.lifecycle_state_machine_proof.transition_relation_table]
    assert_eq!(lifecycle_states().len(), LIFECYCLE_STATE_COUNT);
    assert_eq!(lifecycle_actions().len(), LIFECYCLE_ACTION_COUNT);
    assert_eq!(allowed_transition_relation().len(), LIFECYCLE_TRANSITION_COUNT);
    assert_eq!(action_target_relation().len(), LIFECYCLE_ACTION_TARGET_COUNT);
    assert!(lifecycle_states().iter().all(|state| !state.as_str().is_empty()));
    assert!(lifecycle_actions().iter().all(|action| !action.as_str().is_empty()));

    for (left_index, left) in allowed_transition_relation().iter().enumerate() {
        for right in allowed_transition_relation().iter().skip(left_index + 1) {
            assert_ne!(left, right, "duplicate lifecycle transition edge");
        }
    }
}

#[test]
fn every_declared_lifecycle_edge_passes_with_matching_action() {
    // r[verify molten.lifecycle_state_machine_proof.transition_relation_table]
    // r[verify molten.lifecycle_state_machine_proof.action_target_matrix]
    for transition in allowed_transition_relation() {
        let input = matrix_transition_input(
            transition.from_state,
            transition.to_state,
            matching_action_for_target(transition.to_state),
        );
        let receipt = transition_receipt(&input).expect("matrix receipt");

        assert_eq!(receipt.decision, "pass");
        assert!(receipt.diagnostics.is_empty());
    }
}

#[test]
fn supervisor_decision_is_explicit_action_target_escape_hatch_for_allowed_edges() {
    // r[verify molten.lifecycle_state_machine_proof.action_target_matrix]
    for transition in allowed_transition_relation() {
        let input = matrix_transition_input(transition.from_state, transition.to_state, Action::SupervisorDecision);
        let receipt = transition_receipt(&input).expect("supervisor matrix receipt");

        assert_eq!(receipt.decision, "pass");
        assert!(receipt.diagnostics.is_empty());
    }
}

#[test]
fn every_unlisted_lifecycle_edge_denies() {
    // r[verify molten.lifecycle_state_machine_proof.transition_relation_table]
    for from_state in lifecycle_states() {
        for to_state in lifecycle_states().iter().filter(|to_state| !allowed_transition(*from_state, **to_state)) {
            let input = matrix_transition_input(*from_state, *to_state, matching_action_for_target(*to_state));
            let receipt = transition_receipt(&input).expect("matrix denial receipt");
            let expected = format!("invalid transition {} -> {}", from_state.as_str(), to_state.as_str());

            assert_eq!(receipt.decision, "deny");
            assert!(contains_diagnostic(&receipt, &expected));
        }
    }
}

#[test]
fn mismatched_actions_deny_even_for_allowed_edges() {
    // r[verify molten.lifecycle_state_machine_proof.action_target_matrix]
    for transition in allowed_transition_relation() {
        let action = mismatched_action_for_target(transition.to_state);
        let input = matrix_transition_input(transition.from_state, transition.to_state, action);
        let receipt = transition_receipt(&input).expect("action mismatch receipt");
        let expected =
            format!("action {} does not match target state {}", action.as_str(), transition.to_state.as_str());

        assert_eq!(receipt.decision, "deny");
        assert_eq!(receipt.diagnostics, vec![expected]);
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn trace_events_bind_the_transition_ref_cause_and_policy() {
    let mut input = matrix_transition_input(State::Ready, State::Failed, Action::Fail);
    input.entity_kind = EntityKind::Job;
    input.entity_id = "job-7".to_owned();
    input.cause = "stage-denied".to_owned();
    input.policy_refs = vec![content_ref_from_bytes(b"policy-a")];

    let event = trace_event(&input).expect("trace event");
    let record = transition_record(&input).expect("transition record");

    assert!(event.event_ref.starts_with("blake3:"));
    assert_eq!(event.transition_ref, record.transition_ref);
    assert_eq!(event.cause, "stage-denied");
    assert_eq!(event.policy_refs, input.policy_refs);
    assert_eq!(event.value.symbol_record_fields("lifecycle-trace-event-v1", 8).map(<[_]>::len), Some(8));
    input.entity_id = " ".to_owned();
    assert_error_contains(
        trace_event(&input).expect_err("blank entity denied"),
        "lifecycle entity id must be non-empty",
    );
}
