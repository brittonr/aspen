use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod waking;
mod yielding;

struct SchedulerLimits {
    max_runnables: u64,
    queue_depth: u64,
}

fn limited_scheduler_profile(limits: SchedulerLimits) -> AdmittedTimeProfile {
    let mut limited = descriptor(TimeProfileKind::DeterministicSimulation);
    limited.max_runnables = limits.max_runnables;
    limited.max_scheduler_concurrency = limited.max_scheduler_concurrency.min(limits.max_runnables);
    limited.max_scheduler_queue_depth = limits.queue_depth;
    admit_time_profile(&limited).expect("admitted limited scheduler profile")
}

fn scheduler_command(
    profile: &AdmittedTimeProfile,
    policy: SchedulerPolicy,
    state: &SchedulerState,
    command: &SchedulerCommand,
) -> SchedulerTransition {
    apply_scheduler_command(profile, policy, state, ACTIVE_GENERATION, command).expect("scheduler command")
}

fn scheduler_phase(state: &SchedulerState, key: &RunnableKey) -> RunnablePhase {
    state
        .runnables
        .iter()
        .flatten()
        .find(|runnable| &runnable.key == key)
        .expect("known runnable")
        .phase
}

fn active_runnable_count(state: &SchedulerState) -> usize {
    state
        .runnables
        .iter()
        .flatten()
        .filter(|runnable| !matches!(runnable.phase, RunnablePhase::Completed | RunnablePhase::Cancelled))
        .count()
}

// r[verify molten.audit_f11.atomicity]
#[test]
fn terminal_sequence_exhaustion_rejects_commands_and_bulk_cleanup_atomically() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 2,
        queue_depth: 2,
    });
    let policy = profile.scheduler_policy;
    let running = runnable(RunnableSpec {
        id: "running-at-terminal-bound",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let ready = runnable(RunnableSpec {
        id: "ready-at-terminal-bound",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 2,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: running.clone(),
        priority: 0,
    })
    .next;
    state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, None).expect("running occurrence").next;
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: ready.clone(),
        priority: 0,
    })
    .next;
    state.next_terminal_sequence = u64::MAX;
    let before = state.clone();
    for command in [
        SchedulerCommand::Complete { key: running.clone() },
        SchedulerCommand::Cancel { key: ready.clone() },
    ] {
        assert!(matches!(
            apply_scheduler_command(&profile, policy, &state, ACTIVE_GENERATION, &command),
            Err(SchedulerError::Overflow)
        ));
        assert_eq!(state, before);
    }
    state.next_terminal_sequence = u64::MAX - 1;
    let before = state.clone();
    assert_eq!(cleanup_scheduler_generation_in_place(&mut state, ACTIVE_GENERATION), Err(SchedulerError::Overflow));
    assert_eq!(state, before);
    cleanup_scheduler_generation_in_place(&mut state, STALE_GENERATION).expect("unrelated generation cleanup");
    assert_eq!(state, before);
    state.next_terminal_sequence = 0;
    cleanup_scheduler_generation_in_place(&mut state, ACTIVE_GENERATION).expect("checked bulk cleanup");
    assert_eq!(active_runnable_count(&state), 0);
    assert_eq!(scheduler_phase(&state, &running), RunnablePhase::Cancelled);
    assert_eq!(scheduler_phase(&state, &ready), RunnablePhase::Cancelled);
    assert_eq!(state.next_terminal_sequence, 2);
}

// r[verify molten.audit_f11.freshness]
#[test]
fn occurrence_high_water_denies_renamed_duplicate_issuance_without_eviction() {
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 2,
        queue_depth: 2,
    });
    let policy = profile.scheduler_policy;
    let first = runnable(RunnableSpec {
        id: "original-logical-name",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: first.clone(),
        priority: 0,
    })
    .next;
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Cancel { key: first }).next;
    let before = state.clone();
    let duplicate = runnable(RunnableSpec {
        id: "different-logical-name",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    assert_eq!(
        apply_scheduler_command(&profile, policy, &state, ACTIVE_GENERATION, &SchedulerCommand::Wake {
            key: duplicate,
            priority: 0,
        }),
        Err(SchedulerError::StaleOccurrence { highest: 1, actual: 1 })
    );
    assert_eq!(state, before);
    let fresh = runnable(RunnableSpec {
        id: "original-logical-name",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: state.next_occurrence_sequence().expect("fresh issuance"),
    });
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: fresh.clone(),
        priority: 0,
    })
    .next;
    assert_eq!(scheduler_phase(&state, &fresh), RunnablePhase::Ready);
    assert_eq!(state.highest_occurrence_sequence, fresh.occurrence_sequence);
}

// r[verify molten.audit_f11.retention]
// r[verify molten.audit_f11.freshness]
#[test]
fn eviction_preserves_a_blocked_occurrences_slot_and_exact_identity_resume() {
    const LAST_OCCURRENCE: u64 = 12;
    const TERMINAL_RETENTION: u64 = 2;
    let profile = limited_scheduler_profile(SchedulerLimits {
        max_runnables: 2,
        queue_depth: 2,
    });
    let policy = profile.scheduler_policy;
    let anchor = runnable(RunnableSpec {
        id: "long-lived-blocked",
        generation: ACTIVE_GENERATION,
        occurrence_sequence: 1,
    });
    let mut state = new_scheduler_state(&profile, ACTIVE_GENERATION);
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: anchor.clone(),
        priority: 0,
    })
    .next;
    state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Block { key: anchor.clone() }).next;
    let original_slot = state.runnables[0].clone();
    for sequence in 2..=LAST_OCCURRENCE {
        let fresh = runnable(RunnableSpec {
            id: "repeated-other-work",
            generation: ACTIVE_GENERATION,
            occurrence_sequence: sequence,
        });
        state = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
            key: fresh.clone(),
            priority: 0,
        })
        .next;
        assert_eq!(state.runnables[0], original_slot);
        assert!(state.runnables.len() <= 4);
        state = choose_runnable(&profile, policy, &state, ACTIVE_GENERATION, Some(&fresh))
            .expect("select only Ready work")
            .next;
        let terminal = if sequence % 2 == 0 {
            SchedulerCommand::Complete { key: fresh }
        } else {
            SchedulerCommand::Cancel { key: fresh }
        };
        state = scheduler_command(&profile, policy, &state, &terminal).next;
        let mut retained = state
            .runnables
            .iter()
            .flatten()
            .filter_map(|row| row.terminal_sequence.map(|_| row.key.occurrence_sequence))
            .collect::<Vec<_>>();
        retained.sort();
        let oldest = sequence.saturating_sub(TERMINAL_RETENTION - 1).max(2);
        assert_eq!(retained, (oldest..=sequence).collect::<Vec<_>>());
        assert_eq!(state.runnables[0], original_slot);
        assert_eq!(active_runnable_count(&state), 1);
    }
    let resumed = scheduler_command(&profile, policy, &state, &SchedulerCommand::Wake {
        key: anchor.clone(),
        priority: 0,
    });
    assert_eq!(resumed.action, SchedulerAction::Woken);
    assert_eq!(resumed.next.runnables[0].as_ref().expect("same occupied slot").key, anchor);
    assert_eq!(resumed.next.highest_occurrence_sequence, LAST_OCCURRENCE);
    assert_eq!(
        choose_runnable(&profile, policy, &resumed.next, ACTIVE_GENERATION, Some(&anchor))
            .expect("resume selection")
            .selected,
        anchor
    );
}
