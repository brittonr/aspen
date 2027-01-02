use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn terminal_scheduler_records_stay_within_derived_retention_bound() {
    // r[verify molten.audit_f11.retention]
    const RETENTION_BOUND: u64 = 1;
    const FRESH_OCCURRENCES: u64 = 16;
    let mut descriptor = descriptor(TimeProfileKind::DeterministicSimulation);
    descriptor.max_runnables = RETENTION_BOUND;
    descriptor.max_scheduler_queue_depth = RETENTION_BOUND;
    descriptor.max_scheduler_concurrency = RETENTION_BOUND;
    let profile = admit_time_profile(&descriptor).expect("bounded profile");
    let policy = profile.scheduler_policy;
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    for sequence in 1..=FRESH_OCCURRENCES {
        let key = runnable(RunnableSpec {
            id: "reusable-logical-name",
            generation: ACTIVE_GENERATION,
            occurrence_sequence: sequence,
        });
        state = apply_scheduler_command(&profile, policy, &state, ACTIVE_GENERATION, &SchedulerCommand::Wake {
            key: key.clone(),
            priority: 0,
        })
        .expect("fresh occurrence remains admissible")
        .next;
        state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, None)
            .expect("select fresh occurrence")
            .next;
        state =
            apply_scheduler_command(&profile, policy, &state, ACTIVE_GENERATION, &SchedulerCommand::Complete { key })
                .expect("complete fresh occurrence")
                .next;
        let retained = state
            .runnables
            .iter()
            .flatten()
            .filter(|runnable| matches!(runnable.phase, RunnablePhase::Completed | RunnablePhase::Cancelled))
            .count();
        assert!(
            u64::try_from(retained).expect("terminal count") <= RETENTION_BOUND,
            "retained {retained} terminal occurrences"
        );
    }
}

#[test]
fn scheduler_orders_records_and_replays_choices() {
    let profile = profile();
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    let low = runnable(RunnableSpec {
        id: "low",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let wrong_policy = SchedulerPolicy {
        ordering: SchedulerOrdering::Fifo,
        replay: SchedulerReplayPolicy::Deterministic,
        overload: SchedulerOverloadPolicy::Reject,
    };
    assert!(matches!(
        apply_scheduler_command(&profile, wrong_policy, &state, ACTIVE_GENERATION, &SchedulerCommand::Wake {
            key: low.clone(),
            priority: 0,
        },),
        Err(SchedulerError::PolicyMismatch { .. })
    ));
    let high = runnable(RunnableSpec {
        id: "high",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 2,
    });
    for (key, priority) in [(low.clone(), 0), (high.clone(), 1)] {
        state = apply_scheduler_command(
            &profile,
            scheduler_policy(SchedulerReplayPolicy::Deterministic),
            &state,
            ACTIVE_GENERATION,
            &SchedulerCommand::Wake { key, priority },
        )
        .expect("wake")
        .next;
    }
    let selected = choose_runnable(
        &profile,
        scheduler_policy(SchedulerReplayPolicy::Deterministic),
        &state,
        ACTIVE_GENERATION,
        Some(&high),
    )
    .expect("choose high priority");
    assert_eq!(selected.selected, high);

    let recorded_profile = admit_time_profile(&descriptor(TimeProfileKind::Live)).expect("recorded profile");
    let recorded_policy = scheduler_policy(SchedulerReplayPolicy::RecordedChoiceRequired);
    let recorded_state = apply_scheduler_command(
        &recorded_profile,
        recorded_policy,
        &new_scheduler_state(&recorded_profile, ACTIVE_GENERATION),
        ACTIVE_GENERATION,
        &SchedulerCommand::Wake { key: high, priority: 1 },
    )
    .expect("wake recorded runnable")
    .next;
    assert!(matches!(
        choose_runnable(&recorded_profile, recorded_policy, &recorded_state, ACTIVE_GENERATION, None,),
        Err(SchedulerError::ReplayChoiceRequired)
    ));
}

#[test]
fn scheduler_rejects_duplicate_stale_and_illegal_transitions() {
    let profile = profile();
    let state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    let key = runnable(RunnableSpec {
        id: "work",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let woken = apply_scheduler_command(
        &profile,
        scheduler_policy(SchedulerReplayPolicy::Deterministic),
        &state,
        ACTIVE_GENERATION,
        &SchedulerCommand::Wake {
            key: key.clone(),
            priority: 0,
        },
    )
    .expect("wake");
    assert!(matches!(
        apply_scheduler_command(
            &profile,
            scheduler_policy(SchedulerReplayPolicy::Deterministic),
            &woken.next,
            ACTIVE_GENERATION,
            &SchedulerCommand::Wake {
                key: key.clone(),
                priority: 0
            },
        ),
        Err(SchedulerError::DuplicateRunnable(_))
    ));
    assert!(matches!(
        apply_scheduler_command(
            &profile,
            scheduler_policy(SchedulerReplayPolicy::Deterministic),
            &woken.next,
            ACTIVE_GENERATION,
            &SchedulerCommand::Complete { key },
        ),
        Err(SchedulerError::InvalidPhase { .. })
    ));
    let stale = apply_scheduler_command(
        &profile,
        scheduler_policy(SchedulerReplayPolicy::Deterministic),
        &woken.next,
        ACTIVE_GENERATION,
        &SchedulerCommand::Wake {
            key: runnable(RunnableSpec {
                id: "stale",
                generation: STALE_GENERATION,
                occurrence_sequence: 1,
            }),
            priority: 0,
        },
    )
    .expect("stale command is discarded");
    assert_eq!(stale.action, SchedulerAction::DiscardedStaleGeneration);
}

#[test]
fn fairness_bound_prevents_indefinite_starvation_and_replay_mismatch_fails() {
    let profile = profile();
    let policy = scheduler_policy(SchedulerReplayPolicy::Deterministic);
    let low = runnable(RunnableSpec {
        id: "low-fairness",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let high = runnable(RunnableSpec {
        id: "high-fairness",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 2,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    for (key, priority) in [(low.clone(), 0), (high.clone(), 1)] {
        state = apply_scheduler_command(&profile, policy, &state, ACTIVE_GENERATION, &SchedulerCommand::Wake {
            key,
            priority,
        })
        .expect("wake fairness runnable")
        .next;
    }
    for _ in 0..FAIRNESS_PROBE_CHOICES {
        let selected = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, Some(&high))
            .expect("high selected before fairness bound");
        state =
            apply_scheduler_command(&profile, policy, &selected.next, ACTIVE_GENERATION, &SchedulerCommand::Yield {
                key: high.clone(),
            })
            .expect("yield high")
            .next;
    }
    let fairness_selection = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, Some(&low))
        .expect("fairness selects starved runnable");
    assert_eq!(fairness_selection.selected, low);
    assert!(matches!(
        choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, Some(&high),),
        Err(SchedulerError::UnexpectedReplayChoice(_))
    ));
}
