use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.audit_f10.queue]
// r[verify molten.audit_f10.shared_admission]
#[test]
fn yield_denies_at_the_ready_bound_and_preserves_state() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 4,
        queue_depth: 1,
    });
    let policy = scheduler_policy(SchedulerReplayPolicy::Deterministic);
    let running_key = runnable(RunnableSpec {
        id: "yielding",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let ready_key = runnable(RunnableSpec {
        id: "queued",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 2,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: running_key.clone(),
        priority: 0,
    })
    .next;
    state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, None).expect("select").next;
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: ready_key.clone(),
        priority: 0,
    })
    .next;
    let before = state.clone();

    let denied = scheduler_command(&profile, policy, &state, &SchedulerCommand::Yield {
        key: running_key.clone(),
    });

    assert_eq!(denied.action, SchedulerAction::RejectedOverload);
    assert_eq!(denied.next, before);
    assert_eq!(scheduler_phase(&denied.next, &running_key), RunnablePhase::Running);
    assert_eq!(scheduler_phase(&denied.next, &ready_key), RunnablePhase::Ready);
}

// r[verify molten.audit_f10.queue]
// r[verify molten.audit_f10.atomicity]
#[test]
fn yield_admits_with_ready_capacity_and_takes_a_fresh_position() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 4,
        queue_depth: 2,
    });
    let policy = scheduler_policy(SchedulerReplayPolicy::Deterministic);
    let key = runnable(RunnableSpec {
        id: "yielding",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: key.clone(),
        priority: 0,
    })
    .next;
    state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, None).expect("select").next;
    let sequence_before = state.next_enqueue_sequence;

    let yielded = scheduler_command(&profile, policy, &state, &SchedulerCommand::Yield { key: key.clone() });

    assert_eq!(yielded.action, SchedulerAction::Yielded);
    let record = yielded
        .next
        .runnables
        .iter()
        .flatten()
        .find(|runnable| runnable.key == key)
        .expect("yielded record");
    assert_eq!(record.phase, RunnablePhase::Ready);
    assert_eq!(record.enqueue_sequence, sequence_before);
    assert_eq!(yielded.next.next_enqueue_sequence, sequence_before + 1);
}

// r[verify molten.audit_f10.shared_admission]
#[test]
fn new_wake_denies_at_the_active_bound_while_ready_capacity_exists() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 1,
        queue_depth: 1,
    });
    let policy = scheduler_policy(SchedulerReplayPolicy::Deterministic);
    let running_key = runnable(RunnableSpec {
        id: "running",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let new_key = runnable(RunnableSpec {
        id: "new",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 2,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: running_key.clone(),
        priority: 0,
    })
    .next;
    state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, None).expect("select").next;
    let before = state.clone();

    let denied = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: new_key.clone(),
        priority: 0,
    });

    assert_eq!(denied.action, SchedulerAction::RejectedOverload);
    assert_eq!(denied.next, before);
    assert!(denied.next.runnables.iter().flatten().all(|runnable| runnable.key != new_key));
    assert_eq!(scheduler_phase(&denied.next, &running_key), RunnablePhase::Running);
}

// r[verify molten.audit_f10.queue]
#[test]
fn backpressure_profile_maps_denied_yield_to_backpressure() {
    let mut limited = descriptor(TimeProfileKind::DeterministicSimulation);
    limited.max_scheduler_queue_depth = 1;
    limited.scheduler_policy = SchedulerPolicy {
        ordering: SchedulerOrdering::PriorityThenFifo,
        replay: SchedulerReplayPolicy::Deterministic,
        overload: SchedulerOverloadPolicy::Backpressure,
    };
    let profile = admit_time_profile(&limited).expect("admitted backpressure profile");
    let policy = profile.scheduler_policy;
    let running_key = runnable(RunnableSpec {
        id: "yielding",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let queued_key = runnable(RunnableSpec {
        id: "queued",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 2,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: running_key.clone(),
        priority: 0,
    })
    .next;
    state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, None).expect("select").next;
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: queued_key.clone(),
        priority: 0,
    })
    .next;
    let before = state.clone();

    let denied = scheduler_command(&profile, policy, &state, &SchedulerCommand::Yield {
        key: running_key.clone(),
    });

    assert_eq!(denied.action, SchedulerAction::Backpressure);
    assert_eq!(denied.next, before);
    assert_eq!(scheduler_phase(&denied.next, &running_key), RunnablePhase::Running);
}

// r[verify molten.audit_f09.validation]
// r[verify molten.audit_f10.atomicity]
#[test]
fn stale_generation_wake_and_yield_discard_without_effects() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 2,
        queue_depth: 2,
    });
    let policy = scheduler_policy(SchedulerReplayPolicy::Deterministic);
    let stale = runnable(RunnableSpec {
        id: "stale",
        generation: STALE_GENERATION,
        occurrence_sequence: 1,
    });
    let state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    let before = state.clone();

    let woken = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: stale.clone(),
        priority: 0,
    });
    assert_eq!(woken.action, SchedulerAction::DiscardedStaleGeneration);
    assert_eq!(woken.next, before);

    let yielded = scheduler_command(&profile, policy, &state, &SchedulerCommand::Yield { key: stale });
    assert_eq!(yielded.action, SchedulerAction::DiscardedStaleGeneration);
    assert_eq!(yielded.next, before);
}

// r[verify molten.audit_f10.atomicity]
#[test]
fn yield_denies_invalid_phase_and_exhausted_sequence_without_mutation() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 4,
        queue_depth: 4,
    });
    let policy = scheduler_policy(SchedulerReplayPolicy::Deterministic);
    let key = runnable(RunnableSpec {
        id: "invalid-yield",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: key.clone(),
        priority: 0,
    })
    .next;

    assert!(matches!(
        apply_scheduler_command(&profile, policy, &state, ACTIVE_GENERATION, &SchedulerCommand::Yield {
            key: key.clone()
        },),
        Err(SchedulerError::InvalidPhase {
            expected: RunnablePhase::Running,
            ..
        })
    ));
    assert_eq!(scheduler_phase(&state, &key), RunnablePhase::Ready);

    state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, None).expect("select").next;
    let mut exhausted = state.clone();
    exhausted.next_enqueue_sequence = u64::MAX;
    let before = exhausted.clone();

    assert!(matches!(
        apply_scheduler_command(&profile, policy, &exhausted, ACTIVE_GENERATION, &SchedulerCommand::Yield {
            key: key.clone()
        },),
        Err(SchedulerError::Overflow)
    ));
    assert_eq!(exhausted, before);
    assert_eq!(scheduler_phase(&exhausted, &key), RunnablePhase::Running);
}
