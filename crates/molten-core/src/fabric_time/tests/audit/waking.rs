use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.audit_f09.resume]
// r[verify molten.audit_f09.queue]
#[test]
fn wake_resumes_a_blocked_occurrence_at_the_active_limit() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 1,
        queue_depth: 1,
    });
    let policy = scheduler_policy(SchedulerReplayPolicy::Deterministic);
    let key = runnable(RunnableSpec {
        id: "resumed",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: key.clone(),
        priority: 3,
    })
    .next;
    state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, None).expect("select").next;
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Block { key: key.clone() }).next;
    let blocked = state.clone();

    let resumed = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: key.clone(),
        priority: 7,
    });

    assert_eq!(resumed.action, SchedulerAction::Woken);
    assert_eq!(resumed.next.runnables.len(), blocked.runnables.len());
    assert_eq!(active_runnable_count(&resumed.next), active_runnable_count(&blocked));
    let record = resumed
        .next
        .runnables
        .iter()
        .flatten()
        .find(|runnable| runnable.key == key)
        .expect("resumed record");
    assert_eq!(record.phase, RunnablePhase::Ready);
    assert_eq!(record.priority, 7);
    assert_eq!(record.wait_turns, 0);
    assert_eq!(record.enqueue_sequence, blocked.next_enqueue_sequence);
    assert_eq!(resumed.next.next_enqueue_sequence, blocked.next_enqueue_sequence + 1);
}

// r[verify molten.audit_f09.ordering]
#[test]
fn wake_resume_enters_fifo_order_behind_older_ready_work() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 2,
        queue_depth: 2,
    });
    let policy = scheduler_policy(SchedulerReplayPolicy::Deterministic);
    let resuming = runnable(RunnableSpec {
        id: "resuming",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let older = runnable(RunnableSpec {
        id: "older",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 2,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: resuming.clone(),
        priority: 0,
    })
    .next;
    state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, None).expect("select").next;
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Block { key: resuming.clone() }).next;
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: older.clone(),
        priority: 0,
    })
    .next;

    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: resuming.clone(),
        priority: 0,
    })
    .next;

    let resuming_sequence = state
        .runnables
        .iter()
        .flatten()
        .find(|runnable| runnable.key == resuming)
        .expect("resumed record")
        .enqueue_sequence;
    let older_sequence = state
        .runnables
        .iter()
        .flatten()
        .find(|runnable| runnable.key == older)
        .expect("older record")
        .enqueue_sequence;
    assert!(resuming_sequence > older_sequence, "resume must take a fresh position behind older ready work");
}

// r[verify molten.audit_f09.queue]
#[test]
fn wake_resume_denies_when_the_ready_queue_is_full() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 4,
        queue_depth: 1,
    });
    let policy = scheduler_policy(SchedulerReplayPolicy::Deterministic);
    let blocked_key = runnable(RunnableSpec {
        id: "blocked",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let ready_key = runnable(RunnableSpec {
        id: "ready",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 2,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: blocked_key.clone(),
        priority: 1,
    })
    .next;
    state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, None).expect("select").next;
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Block {
        key: blocked_key.clone(),
    })
    .next;
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: ready_key.clone(),
        priority: 2,
    })
    .next;
    let before = state.clone();

    let denied = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: blocked_key.clone(),
        priority: 9,
    });

    assert_eq!(denied.action, SchedulerAction::RejectedOverload);
    assert_eq!(denied.next, before);
    assert_eq!(scheduler_phase(&denied.next, &blocked_key), RunnablePhase::Blocked);
    assert_eq!(scheduler_phase(&denied.next, &ready_key), RunnablePhase::Ready);
}

// r[verify molten.audit_f09.resume]
#[test]
fn wake_denies_non_blocked_duplicates_without_mutation() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 4,
        queue_depth: 4,
    });
    let policy = scheduler_policy(SchedulerReplayPolicy::Deterministic);
    let ready_key = runnable(RunnableSpec {
        id: "ready-duplicate",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: ready_key.clone(),
        priority: 0,
    })
    .next;
    assert!(matches!(
        apply_scheduler_command(
            &profile,
            policy,
            &state,
            ACTIVE_GENERATION,
            &SchedulerCommand::Wake { key: ready_key.clone(), priority: 0 },
        ),
        Err(SchedulerError::DuplicateRunnable(duplicate)) if duplicate == ready_key
    ));
    assert_eq!(scheduler_phase(&state, &ready_key), RunnablePhase::Ready);

    state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, None).expect("select").next;
    assert!(matches!(
        apply_scheduler_command(&profile, policy, &state, ACTIVE_GENERATION, &SchedulerCommand::Wake {
            key: ready_key.clone(),
            priority: 0
        },),
        Err(SchedulerError::DuplicateRunnable(_))
    ));
    assert_eq!(scheduler_phase(&state, &ready_key), RunnablePhase::Running);

    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Complete { key: ready_key.clone() }).next;
    assert!(matches!(
        apply_scheduler_command(&profile, policy, &state, ACTIVE_GENERATION, &SchedulerCommand::Wake {
            key: ready_key.clone(),
            priority: 0
        },),
        Err(SchedulerError::DuplicateRunnable(_))
    ));
    assert_eq!(scheduler_phase(&state, &ready_key), RunnablePhase::Completed);

    let cancelled_key = runnable(RunnableSpec {
        id: "cancelled-duplicate",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 2,
    });
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: cancelled_key.clone(),
        priority: 0,
    })
    .next;
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Cancel {
        key: cancelled_key.clone(),
    })
    .next;
    assert!(matches!(
        apply_scheduler_command(&profile, policy, &state, ACTIVE_GENERATION, &SchedulerCommand::Wake {
            key: cancelled_key.clone(),
            priority: 0
        },),
        Err(SchedulerError::DuplicateRunnable(_))
    ));
    assert_eq!(scheduler_phase(&state, &cancelled_key), RunnablePhase::Cancelled);
}

// r[verify molten.audit_f09.ordering]
#[test]
fn wake_resume_overflow_preserves_state() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 2,
        queue_depth: 2,
    });
    let policy = scheduler_policy(SchedulerReplayPolicy::Deterministic);
    let key = runnable(RunnableSpec {
        id: "exhausted",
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
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Block { key: key.clone() }).next;
    let mut exhausted = state.clone();
    exhausted.next_enqueue_sequence = u64::MAX;
    let before = exhausted.clone();

    assert!(matches!(
        apply_scheduler_command(&profile, policy, &exhausted, ACTIVE_GENERATION, &SchedulerCommand::Wake {
            key: key.clone(),
            priority: 0
        },),
        Err(SchedulerError::Overflow)
    ));
    assert_eq!(exhausted, before);
    assert_eq!(scheduler_phase(&exhausted, &key), RunnablePhase::Blocked);
}
