use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// Regression tests for monotonic counters, recorded RNG ranges, honest rollback
// receipts, actor-attributed facet turns, facet-stop retraction notices, and
// force-run demand precedence.

pub(super) const DETERMINISM_SEED: u64 = 13;
pub(super) const DETERMINISM_RANDOM_UPPER: u64 = 10;
pub(super) const DETERMINISM_SERVICE_REF: &str =
    "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
pub(super) const DETERMINISM_DEMANDER_REF: &str = "scope:determinism-demander";

#[derive(Clone, Copy)]
pub(super) struct DeterminismCounters {
    pub(super) logical_time: u64,
    pub(super) effect_sequence: u64,
}

pub(super) fn determinism_state_with_counters(counters: DeterminismCounters) -> RuntimeState {
    let mut snapshot = RuntimeState::new(DETERMINISM_SEED).snapshot();
    snapshot.logical_time = counters.logical_time;
    snapshot.effect_sequence = counters.effect_sequence;
    RuntimeState::from_snapshot(snapshot).expect("restorable counters")
}

pub(super) fn determinism_ready_value() -> RuntimeValue {
    RuntimeValue::string("service.ready")
}

pub(super) fn determinism_exact_pattern(value: &RuntimeValue) -> RuntimeValue {
    RuntimeValue::new(RuntimePattern::exact(value.clone()).to_value())
}

pub(super) fn determinism_retraction_notices(events: &[RuntimeEvent]) -> Vec<&RuntimeEvent> {
    events
        .iter()
        .filter(|event| matches!(event, RuntimeEvent::AssertionRetractionObserved { .. }))
        .collect()
}

pub(super) fn determinism_committed_actor(events: &[RuntimeEvent]) -> String {
    events
        .iter()
        .find_map(|event| event.causal_turn_entry().map(|entry| entry.actor))
        .expect("the committed turn record")
}

#[test]
fn recorded_clock_regression_and_exhaustion_are_denied() {
    // r[verify molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    let mut state = determinism_state_with_counters(DeterminismCounters {
        logical_time: 40,
        effect_sequence: 0,
    });
    let request = state
        .begin_effect_for_step(&RuntimeStep::Clock {
            actor: "clock-actor".into(),
        })
        .expect("checked sequence")
        .expect("clock request");
    let before = state.snapshot();

    let regression = recorded_effect_response_transition(&before, &request, 39).expect_err("regression denied");
    assert!(regression.to_string().contains("regresses logical time 40"), "{regression}");
    for exhausted in [u64::MAX - 1, u64::MAX] {
        let error = recorded_effect_response_transition(&before, &request, exhausted).expect_err("exhaustion denied");
        assert!(error.to_string().contains("logical time is exhausted"), "{error}");
    }

    let same = recorded_effect_response_transition(&before, &request, 40).expect("equal time is monotonic");
    assert_eq!(same.after.logical_time, 41);
    let highest = recorded_effect_response_transition(&before, &request, u64::MAX - 2).expect("highest restorable");
    assert_eq!(highest.after.logical_time, u64::MAX - 1);
    RuntimeState::from_snapshot(highest.after).expect("the replayed snapshot restores");
}

#[test]
fn recorded_random_value_must_lie_below_its_upper_bound() {
    // r[verify molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    let mut state = RuntimeState::new(DETERMINISM_SEED);
    let request = state
        .begin_effect_for_step(&RuntimeStep::Random {
            actor: "random-actor".into(),
            upper: DETERMINISM_RANDOM_UPPER,
        })
        .expect("checked sequence")
        .expect("random request");
    let before = state.snapshot();
    for out_of_range in [DETERMINISM_RANDOM_UPPER, DETERMINISM_RANDOM_UPPER + 1, u64::MAX] {
        let error =
            recorded_effect_response_transition(&before, &request, out_of_range).expect_err("out-of-range denied");
        assert!(error.to_string().contains("outside the admitted range 0..10"), "{error}");
    }
    let accepted = recorded_effect_response_transition(&before, &request, DETERMINISM_RANDOM_UPPER - 1)
        .expect("in-range value replays");
    assert_ne!(accepted.after.rng_state, before.rng_state);

    let empty_range = RuntimeEvent::EffectRequest {
        effect: RuntimeEffect::Random,
        actor: "random-actor".into(),
        sequence: before.effect_sequence,
        upper: Some(0),
    };
    recorded_effect_response_transition(&before, &empty_range, 0).expect_err("an empty range admits no value");
    let mut live = RuntimeState::new(DETERMINISM_SEED);
    let live_before = live.snapshot();
    live.apply_step_with_predicate_receipt(&RuntimeStep::Random {
        actor: "random-actor".into(),
        upper: 0,
    })
    .expect_err("a live empty range is denied too");
    assert_eq!(live.snapshot(), live_before);
}

#[test]
fn live_counters_never_reach_an_unrestorable_maximum() {
    // r[verify molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    let clock = RuntimeStep::Clock {
        actor: "clock-actor".into(),
    };
    let random = RuntimeStep::Random {
        actor: "random-actor".into(),
        upper: DETERMINISM_RANDOM_UPPER,
    };

    let mut time_exhausted = determinism_state_with_counters(DeterminismCounters {
        logical_time: u64::MAX - 1,
        effect_sequence: 0,
    });
    let before = time_exhausted.snapshot();
    let error = time_exhausted.apply_step_with_predicate_receipt(&clock).expect_err("logical time exhausted");
    assert!(error.to_string().contains("logical time is exhausted"), "{error}");
    assert_eq!(time_exhausted.snapshot(), before, "no partial counter advance");
    assert!(matches!(time_exhausted.apply_step(&clock).as_slice(), [RuntimeEvent::TurnRolledBack { .. }]));
    assert_eq!(time_exhausted.snapshot(), before);

    let mut sequence_exhausted = determinism_state_with_counters(DeterminismCounters {
        logical_time: 0,
        effect_sequence: u64::MAX - 1,
    });
    let before = sequence_exhausted.snapshot();
    for step in [&clock, &random] {
        let error = sequence_exhausted.apply_step_with_predicate_receipt(step).expect_err("sequence exhausted");
        assert!(error.to_string().contains("effect sequence is exhausted"), "{error}");
        sequence_exhausted
            .begin_effect_for_step(step)
            .expect_err("a recorded request cannot exhaust it either");
        assert_eq!(sequence_exhausted.snapshot(), before);
    }

    let mut last_tick = determinism_state_with_counters(DeterminismCounters {
        logical_time: u64::MAX - 2,
        effect_sequence: u64::MAX - 2,
    });
    let (events, receipt) = last_tick.apply_step_with_predicate_receipt(&clock).expect("last restorable tick");
    assert!(receipt.is_none());
    assert!(matches!(events.as_slice(), [
        RuntimeEvent::EffectRequest { sequence, .. },
        RuntimeEvent::EffectResponse { value, .. }
    ] if *sequence == u64::MAX - 2 && *value == u64::MAX - 2));
    let snapshot = last_tick.snapshot();
    assert_eq!((snapshot.logical_time, snapshot.effect_sequence), (u64::MAX - 1, u64::MAX - 1));
    RuntimeState::from_snapshot(snapshot).expect("the advanced snapshot restores");
}

#[test]
fn rolled_back_retraction_returns_only_a_rollback_receipt() {
    // r[verify molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    let ready = determinism_ready_value();
    let step = RuntimeStep::Retract {
        actor: "owner-a".into(),
        value: ready.clone(),
    };
    let mut state = RuntimeState::new(DETERMINISM_SEED);
    let before = state.snapshot();
    let turn = state.begin_turn(&step);

    let (events, receipt) = state.apply_step_with_predicate_receipt(&step).expect("rollback is an outcome");
    let receipt = receipt.expect("rollback receipt");
    assert_eq!(events, vec![RuntimeEvent::TurnRolledBack {
        actor: "owner-a".to_string(),
        reason: RETRACTION_WITHOUT_ASSERTION.to_string(),
    }]);
    let rolled_back = crate::predicates::turn_transition_input_ref(&before, &turn, &before, TurnOutcome::RolledBack);
    let committed = crate::predicates::turn_transition_input_ref(&before, &turn, &before, TurnOutcome::Committed);
    assert_eq!(receipt.input_ref, rolled_back, "the receipt binds the rolled-back outcome");
    assert_ne!(receipt.input_ref, committed, "the receipt never claims a commit");
    assert_eq!(state.snapshot(), before);

    let (direct_events, _) = state.commit_turn_with_predicate_receipt(turn).expect("direct staged rollback");
    assert!(matches!(direct_events.as_slice(), [RuntimeEvent::TurnRolledBack { .. }]));

    let owner_facet = FacetTarget {
        actor: "owner-a",
        facet_id: "facet:owner",
    };
    state
        .apply_facet_create(FacetCreate {
            actor: "owner-a",
            facet_id: "facet:owner",
            parent: None,
            stop_handler_ref: None,
        })
        .expect("facet");
    let (facet_events, _) = state.apply_facet_retract(owner_facet, &ready).expect("facet rollback");
    assert!(matches!(facet_events.as_slice(), [RuntimeEvent::TurnRolledBack { .. }]));

    state.apply_step(&RuntimeStep::Assert {
        actor: "owner-a".into(),
        value: ready.clone(),
    });
    let (held_events, held_receipt) = state.apply_step_with_predicate_receipt(&step).expect("held retraction");
    assert!(matches!(held_events.as_slice(), [
        RuntimeEvent::AssertionRetracted { .. },
        RuntimeEvent::TurnCommitted { .. }
    ]));
    assert_eq!(held_receipt.expect("commit receipt").decision, PredicateDecision::Pass);
}

#[test]
fn facet_turns_are_attributed_to_the_owning_actor() {
    // r[verify molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    let ready = determinism_ready_value();
    let pattern = determinism_exact_pattern(&ready);
    let mut state = RuntimeState::new(DETERMINISM_SEED);
    let root = FacetTarget {
        actor: "actor-1",
        facet_id: "facet:root",
    };
    let turns = [
        state
            .apply_facet_create(FacetCreate {
                actor: "actor-1",
                facet_id: "facet:root",
                parent: None,
                stop_handler_ref: None,
            })
            .expect("create")
            .0,
        state.apply_facet_assert(root, &ready).expect("assert").0,
        state.apply_facet_observe(root, &pattern).expect("observe").0,
        state.apply_facet_retract(root, &ready).expect("retract").0,
        state.apply_facet_stop(root).expect("stop").0,
    ];
    for events in &turns {
        assert_eq!(determinism_committed_actor(events), "actor-1");
    }
}
