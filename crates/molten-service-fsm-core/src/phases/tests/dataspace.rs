//! Turn-failure rollback and scope-cleanup receipts over the dataspace kernel.

use molten_dataspace_core::dataspace::*;
use molten_dataspace_core::datum::*;
use molten_dataspace_core::journal::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

struct AssertStepSpec<'a> {
    actor: &'a str,
    value: &'a str,
}

fn assert_step(spec: AssertStepSpec<'_>) -> RuntimeStep {
    RuntimeStep::Assert {
        actor: spec.actor.to_owned(),
        value: RuntimeValue::string(spec.value),
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn failed_turn_rolls_back_pending_actions_and_records_discarded_refs() {
    let state = RuntimeState::new(1);
    let step = assert_step(AssertStepSpec {
        actor: "actor-1",
        value: "service.ready",
    });
    let before = state.snapshot();
    let turn = state.begin_turn(&step);
    let events = state.rollback_turn(turn.clone(), step.primary_actor(), "policy denied");
    let after = state.snapshot();
    let policy_ref = content_ref_from_bytes(b"policy");
    let receipt = turn_failure_receipt(&TurnFailureInput {
        entity_kind: EntityKind::Actor,
        entity_id: "actor-1",
        failure_kind: TurnFailureKind::Denial,
        cause: "policy denied",
        before: &before,
        after_rollback: &after,
        pending_turn: &turn,
        vat_delta_refs: &[],
        one_shot_effect_refs: &[],
        policy_refs: &[policy_ref],
        evidence_refs: &[],
        logical_step: 3,
    })
    .expect("turn failure receipt");

    assert_eq!(receipt.decision, "pass");
    assert_eq!(before, after);
    assert!(matches!(events.as_slice(), [RuntimeEvent::TurnRolledBack { .. }]));
    assert_eq!(receipt.value.symbol_record_fields("lifecycle-turn-failure-v1", 17).map(<[_]>::len), Some(17));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn failed_turn_receipt_denies_if_rollback_mutated_state() {
    let mut state = RuntimeState::new(1);
    let step = assert_step(AssertStepSpec {
        actor: "actor-1",
        value: "service.ready",
    });
    let before = state.snapshot();
    let turn = state.begin_turn(&step);
    state.apply_step(&step);
    let after = state.snapshot();
    let mut input = TurnFailureInput {
        entity_kind: EntityKind::Actor,
        entity_id: "actor-1",
        failure_kind: TurnFailureKind::ValidationFailure,
        cause: "validation failed",
        before: &before,
        after_rollback: &after,
        pending_turn: &turn,
        vat_delta_refs: &[],
        one_shot_effect_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
        logical_step: 4,
    };
    let receipt = turn_failure_receipt(&input).expect("turn failure receipt");

    assert_eq!(receipt.decision, "deny");
    assert_eq!(receipt.diagnostics, vec!["rollback state differs from before state".to_owned()]);
    input.cause = " ";
    assert_error_contains(
        turn_failure_receipt(&input).expect_err("blank cause"),
        "turn failure cause must be non-empty",
    );
    input.entity_id = "";
    assert_error_contains(
        turn_failure_receipt(&input).expect_err("blank id"),
        "turn failure entity id must be non-empty",
    );
}

fn cleanup_input<'a>(
    id: &'a str,
    before: &'a molten_dataspace_core::dataspace::RuntimeSnapshot,
    after: &'a molten_dataspace_core::dataspace::RuntimeSnapshot,
    cleanup: &'a RuntimeScopeCleanup,
    logical_step: u64,
) -> ScopeCleanupInput<'a> {
    ScopeCleanupInput {
        entity_kind: EntityKind::Actor,
        entity_id: id,
        cause: "cleanup",
        before,
        after_cleanup: after,
        cleanup,
        live_ref_refs: &[],
        resource_refs: &[],
        evidence_refs: &[],
        logical_step,
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn scope_cleanup_is_idempotent_and_receipt_backed() {
    let mut state = RuntimeState::new(1);
    state.apply_step(&assert_step(AssertStepSpec {
        actor: "actor-1",
        value: "service.ready",
    }));
    let before_first = state.snapshot();
    let first_cleanup = state.cleanup_actor_scope("actor-1");
    let after_first = state.snapshot();
    let first_receipt =
        scope_cleanup_receipt(&cleanup_input("actor-1", &before_first, &after_first, &first_cleanup, 6))
            .expect("first cleanup receipt");

    let before_second = state.snapshot();
    let second_cleanup = state.cleanup_actor_scope("actor-1");
    let after_second = state.snapshot();
    let second_receipt =
        scope_cleanup_receipt(&cleanup_input("actor-1", &before_second, &after_second, &second_cleanup, 7))
            .expect("second cleanup receipt");

    assert_eq!(first_receipt.decision, "pass");
    assert_eq!(second_receipt.decision, "pass");
    assert_ne!(before_first, after_first);
    assert_eq!(before_second, after_second);
    assert!(second_cleanup.assertion_refs.is_empty());
    assert!(second_cleanup.observer_refs.is_empty());
    assert!(second_cleanup.message_refs.is_empty());
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn scope_cleanup_is_idempotent_and_ownership_bound() {
    let mut state = RuntimeState::new(1);
    state.apply_step(&assert_step(AssertStepSpec {
        actor: "service:frontend",
        value: "service.ready",
    }));
    let before_first = state.snapshot();
    let first_cleanup = state.cleanup_actor_scope("service:frontend");
    let after_first = state.snapshot();
    let first_input = ScopeCleanupInput {
        entity_kind: EntityKind::Service,
        cause: "stop",
        ..cleanup_input("service:frontend", &before_first, &after_first, &first_cleanup, 12)
    };
    let first_receipt = scope_cleanup_receipt(&first_input).expect("first service cleanup receipt");
    let before_second = state.snapshot();
    let second_cleanup = state.cleanup_actor_scope("service:frontend");
    let after_second = state.snapshot();
    let second_receipt = scope_cleanup_receipt(&ScopeCleanupInput {
        before: &before_second,
        after_cleanup: &after_second,
        cleanup: &second_cleanup,
        logical_step: 13,
        ..first_input
    })
    .expect("second service cleanup receipt");
    let stale_cleanup = RuntimeScopeCleanup {
        actor: "service:frontend".to_owned(),
        assertion_refs: vec![content_ref_from_bytes(b"stale-assertion")],
        observer_refs: Vec::new(),
        message_refs: Vec::new(),
        cause: RuntimeTurnCause::Cleanup,
    };
    let stale_receipt = scope_cleanup_receipt(&ScopeCleanupInput {
        cause: "stale-cleanup",
        before: &before_second,
        after_cleanup: &after_second,
        cleanup: &stale_cleanup,
        logical_step: 14,
        ..first_input
    })
    .expect("stale service cleanup receipt");
    let non_owned_receipt = scope_cleanup_receipt(&ScopeCleanupInput {
        entity_id: "service:backend",
        cause: "wrong-owner",
        logical_step: 15,
        ..first_input
    })
    .expect("non-owned service cleanup receipt");
    assert_eq!(first_receipt.decision, "pass");
    assert_eq!(second_receipt.decision, "pass");
    assert_eq!(before_second, after_second);
    assert!(second_cleanup.assertion_refs.is_empty());
    assert_eq!(stale_receipt.decision, "deny");
    assert!(stale_receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("state did not change")));
    assert_eq!(non_owned_receipt.decision, "deny");
    assert!(non_owned_receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("cleanup actor")));
    let mut unsorted = vec![content_ref_from_bytes(b"z"), content_ref_from_bytes(b"a")];
    unsorted.sort();
    unsorted.reverse();
    let error = scope_cleanup_receipt(&ScopeCleanupInput {
        live_ref_refs: &unsorted,
        ..first_input
    })
    .expect_err("unsorted live refs denied");
    assert_error_contains(error, "live ref refs must be sorted and unique");
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[hegel::test(test_cases = 8)]
fn hegel_cleanup_idempotence_no_leaks_and_restart_bounds(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(5));
    let actor = format!("actor-{salt}");
    let mut state = RuntimeState::new(1);
    for index in 0..=(salt % 2) {
        state.apply_step(&assert_step(AssertStepSpec {
            actor: &actor,
            value: &format!("service.ready.{index}"),
        }));
    }
    let _first = state.cleanup_actor_scope(&actor);
    let before_second = state.snapshot();
    let second = state.cleanup_actor_scope(&actor);
    let after_second = state.snapshot();
    assert_eq!(before_second, after_second);
    assert!(second.assertion_refs.is_empty());
    assert!(after_second.assertions.iter().all(|assertion| assertion.actor != actor));

    let policy_ref = content_ref_from_bytes(b"restart-policy");
    let failure_ref = content_ref_from_bytes(format!("failure-{salt}").as_bytes());
    let policy = SupervisorPolicy {
        supervisor_id: "sup".to_owned(),
        strategy: RestartStrategy::Bounded,
        restart_window: Some(RestartWindow {
            start_step: 0,
            end_step: 10,
            max_restarts: 3,
        }),
        policy_refs: vec![policy_ref],
    };
    let receipt = supervisor_decision_receipt(&SupervisorDecisionInput {
        policy: &policy,
        child_id: &actor,
        child_failure_ref: &failure_ref,
        restart_count_in_window: salt,
        logical_step: 5,
        evidence_refs: &[],
    })
    .expect("restart receipt");
    let expected = if salt >= 3 { "deny" } else { "restart" };
    assert_eq!(receipt.decision, expected);
}
