use super::*;

pub(super) type RuntimeEvent = crate::turn::RuntimeEvent;
pub(super) type RuntimeState = crate::dataspace::RuntimeState;
pub(super) type RuntimeStep = crate::turn::RuntimeStep;
pub(super) type TestCase = hegel::TestCase;

pub(super) const PROPERTY_MAX_COLLECTION_LEN: usize = 4;
pub(super) const PROPERTY_MAX_SALT: u64 = 1_000_000;
pub(super) const TURN_COMMIT_TEST_SEED: u64 = 1;
pub(super) const TURN_RECEIPT_REQUIRED_CHECKS: &[&str] = &[
    "trellis-bounded-turn-delta",
    "pending-actions-invisible-before-commit",
    "atomic-commit",
    "rollback-preserves-committed-state",
    "turn-event-refs-bound",
];

pub(super) fn draw_property_salt(tc: &TestCase) -> u64 {
    tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(PROPERTY_MAX_SALT))
}

pub(super) fn draw_property_collection_len(tc: &TestCase) -> usize {
    tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(PROPERTY_MAX_COLLECTION_LEN))
}

pub(super) fn draw_property_bool(tc: &TestCase) -> bool {
    tc.draw(hegel::generators::booleans())
}

pub(super) fn sorted_refs(mut refs: Vec<String>) -> Vec<String> {
    refs.sort();
    refs
}

pub(super) fn deterministic_ref(label: &str) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::string(label))
}

pub(super) fn property_ref(label: &str, salt: u64, index: usize) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::string(format!(
        "{label}-{salt}-{index}"
    )))
}

pub(super) fn property_refs(label: &str, salt: u64, count: usize) -> Vec<String> {
    let mut refs = (0..count).map(|index| property_ref(label, salt, index)).collect::<Vec<_>>();
    refs.sort();
    refs
}

pub(super) fn assert_turn_receipt_binds_transition(
    receipt: &RuntimePredicateReceipt,
    before: &RuntimeSnapshot,
    turn: &PendingTurn,
    after: &RuntimeSnapshot,
    outcome: TurnOutcome,
    decision: PredicateDecision,
) {
    let before_ref = before.snapshot_ref();
    let after_ref = after.snapshot_ref();
    assert_eq!(receipt.state_refs, vec![before_ref, after_ref]);
    assert_eq!(receipt.input_ref, turn_transition_input_ref(before, turn, after, outcome));
    assert_eq!(receipt.decision, decision);
    for required_check in TURN_RECEIPT_REQUIRED_CHECKS.iter().copied() {
        assert!(
            receipt.checks.iter().any(|check| check == required_check),
            "missing turn receipt check {required_check}"
        );
    }
    crate::error::validate_content_ref(&receipt.input_ref).expect("input ref");
    crate::error::validate_content_ref(&receipt.receipt_ref).expect("receipt ref");
    assert_eq!(molten_preserves_core::build::canonical_hash(&receipt.value), receipt.receipt_ref);
}

#[test]
fn assertion_visibility_preserves_duplicates_until_final_owner() {
    let ready = RuntimeValue::string("service.ready");
    let mut state = RuntimeState::new(1);
    state.apply_step(&RuntimeStep::Assert {
        actor: "owner-a".into(),
        value: ready.clone(),
    });
    state.apply_step(&RuntimeStep::Assert {
        actor: "owner-b".into(),
        value: ready.clone(),
    });
    let mut live = OrderedSet::new();
    live.insert("owner-a".to_string());
    live.insert("owner-b".to_string());
    let both = evaluate_assertion_visibility(&state.snapshot(), &ready, &live);
    assert!(both.is_visible);
    assert_eq!(both.visible_owner_refs.len(), 2);
    crate::error::validate_content_ref(&both.receipt.receipt_ref).expect("receipt ref");

    state.apply_step(&RuntimeStep::Retract {
        actor: "owner-a".into(),
        value: ready.clone(),
    });
    let one = evaluate_assertion_visibility(&state.snapshot(), &ready, &live);
    assert!(one.is_visible);
    assert_eq!(one.visible_owner_refs.len(), 1);

    state.apply_step(&RuntimeStep::Retract {
        actor: "owner-b".into(),
        value: ready.clone(),
    });
    let none = evaluate_assertion_visibility(&state.snapshot(), &ready, &live);
    assert_eq!(none.visible_owner_refs.len(), 0);
    assert!(!none.is_visible);
}

#[test]
fn turn_commit_and_rollback_predicates_bind_state_transition() {
    // r[verify molten.runtime_state_machine_proof.turn_commit_delta]
    // r[verify molten.runtime_state_machine_proof.turn_rollback_no_mutation]
    // r[verify molten.runtime_state_machine_proof.turn_predicate_receipts]
    let ready = RuntimeValue::string("service.ready");
    let message_body = RuntimeValue::string("service.payload");
    let mut state = RuntimeState::new(TURN_COMMIT_TEST_SEED);

    let assert = commit_bound_turn(&mut state, &RuntimeStep::Assert {
        actor: "svc".into(),
        value: ready.clone(),
    });
    assert!(matches!(assert.events.as_slice(), [
        RuntimeEvent::AssertionCommitted { .. },
        RuntimeEvent::TurnCommitted { .. }
    ]));
    let direct_assert = evaluate_turn_transition(&assert.before, &assert.turn, &assert.after, TurnOutcome::Committed);
    assert_eq!(assert.receipt.receipt_ref, direct_assert.receipt_ref);

    let observe = commit_bound_turn(&mut state, &RuntimeStep::Observe {
        actor: "watcher".into(),
        pattern: ready.clone(),
    });
    assert!(observe.events.iter().any(|event| matches!(event, RuntimeEvent::ObserveRegistered { .. })));
    assert!(observe.events.iter().any(|event| matches!(event, RuntimeEvent::AssertionObserved { .. })));

    let send = commit_bound_turn(&mut state, &RuntimeStep::Send {
        from: "svc".into(),
        to: "watcher".into(),
        body: message_body,
    });
    assert!(matches!(send.events.as_slice(), [
        RuntimeEvent::MessageDelivered { .. },
        RuntimeEvent::TurnCommitted { .. }
    ]));

    let retract = commit_bound_turn(&mut state, &RuntimeStep::Retract {
        actor: "svc".into(),
        value: ready.clone(),
    });
    assert!(retract.events.iter().any(|event| matches!(event, RuntimeEvent::AssertionRetracted { .. })));
    assert!(retract.events.iter().any(|event| matches!(event, RuntimeEvent::AssertionRetractionObserved { .. })));

    let denied_step = RuntimeStep::Assert {
        actor: "denied".into(),
        value: RuntimeValue::string("denied.pending"),
    };
    let before_denied = state.snapshot();
    let denied_turn = state.begin_turn(&denied_step);
    let (rollback_events, rollback_receipt) =
        state.rollback_turn_with_predicate_receipt(denied_turn.clone(), denied_step.primary_actor(), "policy denied");
    assert_eq!(state.snapshot(), before_denied);
    assert!(matches!(rollback_events.as_slice(), [RuntimeEvent::TurnRolledBack { .. }]));
    assert_turn_receipt_binds_transition(
        &rollback_receipt,
        &before_denied,
        &denied_turn,
        &before_denied,
        TurnOutcome::Denied,
        PredicateDecision::Pass,
    );
    assert_eq!(rolled_back_turn_snapshot(&before_denied), before_denied);
    assert_unchanged_turn_outcomes(&before_denied, &denied_turn);
}

/// The snapshots, pending turn, events, and predicate receipt of one committed turn.
pub(super) struct CommittedTurn {
    before: RuntimeSnapshot,
    turn: PendingTurn,
    after: RuntimeSnapshot,
    events: Vec<RuntimeEvent>,
    receipt: RuntimePredicateReceipt,
}

/// Stages and commits `step`; staging leaves the state unchanged, the commit reaches the expected
/// snapshot, and the receipt binds the committed transition.
pub(super) fn commit_bound_turn(state: &mut RuntimeState, step: &RuntimeStep) -> CommittedTurn {
    let before = state.snapshot();
    let turn = state.begin_turn(step);
    assert_eq!(state.snapshot(), before);
    let after = committed_turn_snapshot(&before, &turn);
    let (events, receipt) = state.commit_turn_with_predicate_receipt(turn.clone()).expect("runtime predicate commit");
    assert_eq!(state.snapshot(), after);
    assert_turn_receipt_binds_transition(
        &receipt,
        &before,
        &turn,
        &after,
        TurnOutcome::Committed,
        PredicateDecision::Pass,
    );
    CommittedTurn {
        before,
        turn,
        after,
        events,
        receipt,
    }
}

/// Failed and rolled-back outcomes over an unchanged snapshot pass, and a committed outcome over it
/// is stale.
pub(super) fn assert_unchanged_turn_outcomes(before: &RuntimeSnapshot, turn: &PendingTurn) {
    for outcome in [TurnOutcome::Failed, TurnOutcome::RolledBack] {
        let receipt = evaluate_turn_transition(before, turn, before, outcome);
        assert_turn_receipt_binds_transition(&receipt, before, turn, before, outcome, PredicateDecision::Pass);
    }
    let stale = evaluate_turn_transition(before, turn, before, TurnOutcome::Committed);
    assert_turn_receipt_binds_transition(&stale, before, turn, before, TurnOutcome::Committed, PredicateDecision::Deny);
    assert!(stale.diagnostics.iter().any(|diagnostic| diagnostic == "turn-transition-state-mismatch"));
}

#[test]
fn bounded_pattern_matching_is_deterministic() {
    let value = RuntimeValue::string("service.ready");
    let exact = evaluate_pattern_match(&RuntimePattern::exact(value.clone()), &value);
    assert!(exact.is_match);
    assert_eq!(exact.bindings.len(), 0);
    let wildcard = evaluate_pattern_match(&RuntimePattern::wildcard("subject"), &value);
    assert!(wildcard.is_match);
    assert_eq!(wildcard.bindings, vec![("subject".to_string(), value.value_ref().to_string())]);
}

#[test]
fn observe_initial_delivery_identifies_current_visible_assertions() {
    let ready = RuntimeValue::string("service.ready");
    let other = RuntimeValue::string("service.other");
    let mut state = RuntimeState::new(1);
    state.apply_step(&RuntimeStep::Assert {
        actor: "owner-a".into(),
        value: ready.clone(),
    });
    state.apply_step(&RuntimeStep::Assert {
        actor: "owner-b".into(),
        value: other,
    });
    let observer = RuntimeObserver {
        actor: "watcher".to_string(),
        pattern: ready,
        facet: None,
    };
    let result = evaluate_observe_initial_delivery(&state.snapshot(), &observer).expect("delivery");
    assert_eq!(result.delivered_assertion_refs.len(), 1);
    assert_eq!(result.receipt.decision, PredicateDecision::Pass);
}
