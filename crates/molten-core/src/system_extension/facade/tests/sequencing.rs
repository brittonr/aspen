use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn postponed_event_and_stale_timer_are_rejected_together() {
    let facade = admitted_state_machine();
    let mut state = runtime_state("idle");
    state.postponed = vec![FacadePostponedEvent {
        kind: "configure".to_string(),
        payload_ref: Some(HASH_B.to_string()),
        logical_tick: 5,
    }];
    let admission = admit_facade_event(&facade, &state, &event("configure", state.turn_sequence))
        .expect("a postponable event is admitted while the bound holds");
    assert!(matches!(admission, FacadeEventAdmission::Postponed { .. }));

    let stale_timer = FacadeTimerDelivery {
        timer_ref: "timer-stale".to_string(),
        phase: "running".to_string(),
        incarnation: state.incarnation,
        logical_tick: 10,
    };
    let issues = admit_facade_timer(&facade, &state, &stale_timer).expect_err("the stale timer still denies");
    assert!(issues.contains(&FacadeTurnIssue::StaleTimer {
        timer_ref: "timer-stale".to_string(),
        phase: "running".to_string(),
        incarnation: state.incarnation,
    }));
}

#[test]
fn postponement_stays_bounded_and_dead_letters() {
    let facade = admitted_state_machine();
    let mut state = runtime_state("idle");
    state.postponed = vec![
        FacadePostponedEvent {
            kind: "configure".to_string(),
            payload_ref: None,
            logical_tick: 1,
        },
        FacadePostponedEvent {
            kind: "configure".to_string(),
            payload_ref: None,
            logical_tick: 2,
        },
    ];
    let admission = admit_facade_event(&facade, &state, &event("configure", state.turn_sequence))
        .expect("postponement beyond the bound dead-letters instead of extending the queue");
    assert_eq!(admission, FacadeEventAdmission::DeadLettered {
        dead_lettered: vec![FacadePostponedEvent {
            kind: "configure".to_string(),
            payload_ref: Some(HASH_B.to_string()),
            logical_tick: 10,
        }],
    });
}

#[test]
fn parallel_events_to_one_service_cannot_interleave_inside_one_turn() {
    let facade = admitted_facade(FacadeProfile::Service);
    let state = runtime_state("idle");
    let stale = event("command", state.turn_sequence - 1);
    let issues = admit_facade_event(&facade, &state, &stale).expect_err("a parallel event must not interleave");
    assert!(issues.contains(&FacadeTurnIssue::StaleTurn {
        actual: state.turn_sequence - 1,
        expected: state.turn_sequence,
    }));
}

#[test]
fn a_completed_task_stops_without_consuming_restart_budget() {
    let facade = admitted_facade(FacadeProfile::Task);
    let state = runtime_state("running");
    let model_turn = FacadeModelTurn {
        next_phase: "running".to_string(),
        next_state_ref: Some(HASH_D.to_string()),
        replies: vec![HASH_A.to_string()],
        effect_intents: Vec::new(),
        timer_requests: Vec::new(),
        completed: true,
    };
    let turn = lower_facade_turn(&extension_manifest(), &facade, &state, &model_turn).expect("a completed task lowers");
    assert!(turn.completed);
    assert_eq!(turn.next_phase, TASK_COMPLETED_PHASE);
    assert_eq!(task_completion_decision(&facade, TurnCompletion::Completed), Some(TASK_COMPLETED_PHASE));

    let completed_state = FacadeRuntimeState {
        completed: true,
        ..state
    };
    let issues = admit_facade_event(&facade, &completed_state, &event("command", completed_state.turn_sequence))
        .expect_err("a completed task admits no further event");
    assert!(issues.contains(&FacadeTurnIssue::TaskAlreadyCompleted));
}

#[test]
fn facade_lowered_turn_equals_a_hand_written_turn() {
    let facade = admitted_facade(FacadeProfile::Service);
    let state = runtime_state("idle");
    let model_turn = FacadeModelTurn {
        next_phase: "idle".to_string(),
        next_state_ref: Some(HASH_D.to_string()),
        replies: vec![HASH_A.to_string()],
        effect_intents: vec![FacadeEffectIntent {
            port_id: PORT_ID.to_string(),
            port_version: PORT_VERSION.to_string(),
            operation: OPERATION.to_string(),
            input_schema_ref: INPUT_SCHEMA.to_string(),
            output_schema_ref: OUTPUT_SCHEMA.to_string(),
            request_ref: HASH_C.to_string(),
            accounted_bytes: 32,
        }],
        timer_requests: Vec::new(),
        completed: false,
    };
    let turn =
        lower_facade_turn(&extension_manifest(), &facade, &state, &model_turn).expect("the facade lowers the turn");
    let lowered = lower_facade_outcome(&turn);

    let hand_written = crate::system_extension::CallbackOutcome {
        output_refs: vec![HASH_A.to_string()],
        effects: vec![crate::system_extension::TypedEffectRequest {
            target: crate::system_extension::EffectTarget::FabricPort(crate::fabric::FabricPortKey {
                port_id: PORT_ID.to_string(),
                version: PORT_VERSION.to_string(),
            }),
            operation: OPERATION.to_string(),
            input_schema_ref: INPUT_SCHEMA.to_string(),
            output_schema_ref: OUTPUT_SCHEMA.to_string(),
            request_ref: HASH_C.to_string(),
            generation: state.generation,
            incarnation: state.incarnation,
            accounted_bytes: 32,
        }],
        state_ref: Some(HASH_D.to_string()),
        checkpoint_ref: None,
        health: crate::system_extension::HealthState::Healthy,
    };

    assert_eq!(lowered, hand_written);
}

fn running_lifecycle_state() -> crate::system_extension::LifecycleState {
    let installed = crate::system_extension::plan_lifecycle_transition(
        &crate::system_extension::LifecycleState::absent(),
        &crate::system_extension::LifecycleEvent::simple(
            crate::system_extension::LifecycleEventKind::Install,
            crate::system_extension::INITIAL_SYSTEM_EXTENSION_GENERATION,
            crate::system_extension::Incarnation::new(0),
        ),
        crate::system_extension::ResourceUsage::default(),
        2,
    )
    .expect("install");
    let mut state = installed;
    for kind in [
        crate::system_extension::LifecycleEventKind::Admit,
        crate::system_extension::LifecycleEventKind::BeginInitialize,
        crate::system_extension::LifecycleEventKind::InitializeSucceeded,
        crate::system_extension::LifecycleEventKind::BeginStart,
        crate::system_extension::LifecycleEventKind::StartSucceeded,
    ] {
        state = crate::system_extension::plan_lifecycle_transition(
            &state,
            &crate::system_extension::LifecycleEvent::simple(kind, state.generation, state.incarnation),
            crate::system_extension::ResourceUsage::default(),
            2,
        )
        .expect("lifecycle transition");
    }
    assert_eq!(state.phase, crate::system_extension::LifecyclePhase::Running);
    assert_eq!(state.restart_attempts, 0);
    state
}

#[test]
fn a_completed_task_maps_to_the_existing_stopped_transition() {
    let facade = admitted_facade(FacadeProfile::Task);
    let state = runtime_state("running");
    let mut lifecycle = running_lifecycle_state();
    let restart_attempts = lifecycle.restart_attempts;
    for event in task_completion_events(&state) {
        lifecycle = crate::system_extension::plan_lifecycle_transition(
            &lifecycle,
            &event,
            crate::system_extension::ResourceUsage::default(),
            2,
        )
        .expect("the task stop transition");
    }
    assert_eq!(lifecycle.phase, crate::system_extension::LifecyclePhase::Stopped);
    assert_eq!(lifecycle.restart_attempts, restart_attempts);
    assert_eq!(facade.profile, FacadeProfile::Task);
}

#[test]
fn the_state_timeout_is_fenced_by_phase_and_incarnation() {
    let facade = admitted_state_machine();
    let state = runtime_state("idle");
    let entry = facade.phase_entry("idle").expect("the idle phase");
    let intent = state_timeout_intent(entry, &state, 10).expect("a fenced state timeout");
    assert_eq!(intent.phase, "idle");
    assert_eq!(intent.incarnation, state.incarnation);
    assert_eq!(intent.deadline_tick, 40);

    let replacement = FacadeRuntimeState {
        incarnation: crate::system_extension::Incarnation::new(1),
        ..state.clone()
    };
    let issues = admit_facade_timer(&facade, &replacement, &FacadeTimerDelivery {
        timer_ref: intent.timer_ref.clone(),
        phase: intent.phase.clone(),
        incarnation: intent.incarnation,
        logical_tick: intent.logical_tick,
    })
    .expect_err("a state timeout from the previous incarnation must deny");
    assert!(issues.contains(&FacadeTurnIssue::StaleTimer {
        timer_ref: intent.timer_ref,
        phase: "idle".to_string(),
        incarnation: state.incarnation,
    }));
}
