use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn scheduler_epoch_overflow_denies_failover_without_mutation() {
    // r[verify molten.fabric_simulation.assignment_token]
    let state = ReferenceServiceState::DistributedScheduler(DistributedSchedulerState {
        jobs: std::collections::BTreeMap::from([("job-a".to_string(), ReferenceJobState {
            phase: ReferenceJobPhase::Leased,
            lease_owner: Some("worker-a".to_string()),
            lease_epoch: u64::MAX,
            authoritative_completion_ref: None,
        })]),
    });
    let denied = apply_reference_operation(
        &state,
        &ReferenceServiceOperation::DistributedScheduler(DistributedSchedulerOperation::Failover {
            job_id: "job-a".to_string(),
            next_owner: "worker-b".to_string(),
        }),
    )
    .expect_err("epoch overflow denies failover");
    assert!(matches!(denied, ReferenceServiceIssue::LeaseEpochOverflow));
}

#[test]
fn independent_checker_detects_an_accepted_stale_completion() {
    // r[verify molten.fabric_simulation.stale_completion_check]
    let returned = scheduler_owner_returns_state();
    let accepted = accept_completion_ignoring_token(&returned, content_ref('f'));
    assert_eq!(accepted.decision, ReferenceTransitionDecision::Applied);
    assert!(accepted.semantic_invariants.contains(&"completion-requires-current-lease"));
    let history = scheduler_operations_to_owner_returns_with_completion(CompletionInput {
        completion_ref: content_ref('f'),
        assignment_token: scheduler_assignment_token(AssignmentTokenInput {
            job_id: "job-a",
            owner: "worker-a",
            lease_epoch: 1,
        }),
    });
    let issue = check_scheduler_completion_history(&history).expect_err("independent checker must deny");
    assert_eq!(issue, SchedulerCompletionCheckIssue::StaleAssignment {
        position: 4,
        job_id: "job-a".to_string(),
        assignment_epoch: 3,
    });
}

#[test]
fn independent_checker_passes_current_assignments_without_reported_invariants() {
    // r[verify molten.fabric_simulation.stale_completion_check]
    let history = scheduler_operations_to_owner_returns_with_completion(CompletionInput {
        completion_ref: content_ref('c'),
        assignment_token: scheduler_assignment_token(AssignmentTokenInput {
            job_id: "job-a",
            owner: "worker-a",
            lease_epoch: 3,
        }),
    });
    let checked = check_scheduler_completion_history(&history).expect("current assignment passes");
    assert_eq!(checked.completions, 1);
    let direct = vec![
        DistributedSchedulerOperation::Submit {
            job_id: "job-a".to_string(),
        },
        DistributedSchedulerOperation::Lease {
            job_id: "job-a".to_string(),
            owner: "worker-a".to_string(),
        },
        DistributedSchedulerOperation::Complete {
            job_id: "job-a".to_string(),
            owner: "worker-a".to_string(),
            completion_ref: content_ref('e'),
            assignment_token: scheduler_assignment_token(AssignmentTokenInput {
                job_id: "job-a",
                owner: "worker-a",
                lease_epoch: 1,
            }),
        },
    ];
    assert_eq!(check_scheduler_completion_history(&direct).expect("direct history").completions, 1);
}

struct CompletionInput {
    completion_ref: String,
    assignment_token: String,
}

fn scheduler_operations_to_owner_returns_with_completion(input: CompletionInput) -> Vec<DistributedSchedulerOperation> {
    let mut history = scheduler_operations_to_owner_returns();
    history.push(DistributedSchedulerOperation::Complete {
        job_id: "job-a".to_string(),
        owner: "worker-a".to_string(),
        completion_ref: input.completion_ref,
        assignment_token: input.assignment_token,
    });
    history
}

// Deliberately defective variant for the independent checker: it skips the
// assignment-token comparison and still reports the passing invariant names.
fn accept_completion_ignoring_token(
    state: &ReferenceServiceState,
    completion_ref: String,
) -> ReferenceServiceTransition {
    let ReferenceServiceState::DistributedScheduler(current) = state else {
        panic!("scheduler state");
    };
    let mut next = current.clone();
    let job = next.jobs.get_mut("job-a").expect("job");
    job.phase = ReferenceJobPhase::Completed;
    job.authoritative_completion_ref = Some(completion_ref);
    ReferenceServiceTransition {
        next: ReferenceServiceState::DistributedScheduler(next),
        decision: ReferenceTransitionDecision::Applied,
        required_ports: REQUIRED_SIMULATION_PORT_CLASSES.to_vec(),
        semantic_invariants: vec!["single-authoritative-completion", "completion-requires-current-lease"],
    }
}

#[test]
fn replay_comparison_identifies_choice_and_length_divergence() {
    let choice = EligibleChoice {
        kind: SchedulerChoiceKind::Runnable,
        choice_id: "run-a".to_string(),
        node_id: "node-a".to_string(),
        generation: TEST_GENERATION,
        ready_at_tick: FIRST_READY_TICK,
    };
    let expected = [SchedulerChoiceRecord {
        position: 0,
        virtual_tick: FIRST_READY_TICK,
        eligible: vec![choice.clone()],
        selected: choice.clone(),
        semantic_output_ref: content_ref('e'),
    }];
    let matching = compare_replay(&expected, &expected);
    let shorter = compare_replay(&expected, &[]);

    assert!(matching.matches);
    assert!(matching.first_divergence.is_none());
    assert!(!shorter.matches);
    assert_eq!(shorter.first_divergence.as_ref().map(|item| item.position), Some(0));
    assert!(
        shorter
            .first_divergence
            .is_some_and(|divergence| divergence.diagnostic.contains("trace length diverged"))
    );
}

#[test]
fn replay_comparison_reports_first_mismatching_time_generation_and_semantic_output() {
    let choice = EligibleChoice {
        kind: SchedulerChoiceKind::Runnable,
        choice_id: "run-a".to_string(),
        node_id: "node-a".to_string(),
        generation: TEST_GENERATION,
        ready_at_tick: FIRST_READY_TICK,
    };
    let expected = [SchedulerChoiceRecord {
        position: 0,
        virtual_tick: FIRST_READY_TICK,
        eligible: vec![choice.clone()],
        selected: choice.clone(),
        semantic_output_ref: content_ref('e'),
    }];
    let mut tick_diverged = expected.clone();
    tick_diverged[0].virtual_tick = SECOND_READY_TICK;
    let mut generation_diverged = expected.clone();
    generation_diverged[0].selected.generation = NEXT_GENERATION;
    let mut semantic_diverged = expected.clone();
    semantic_diverged[0].semantic_output_ref = content_ref('f');

    let tick = compare_replay(&expected, &tick_diverged);
    let generation = compare_replay(&expected, &generation_diverged);
    let semantic = compare_replay(&expected, &semantic_diverged);

    assert!(!tick.matches);
    assert!(tick.first_divergence.is_some_and(|divergence| divergence.diagnostic.contains("virtual-tick")));
    assert!(!generation.matches);
    assert!(generation.first_divergence.is_some_and(|divergence| divergence.diagnostic.contains("generation")));
    assert!(!semantic.matches);
    assert!(
        semantic
            .first_divergence
            .as_ref()
            .is_some_and(|divergence| divergence.diagnostic.contains("semantic-output-ref"))
    );
    assert_eq!(
        semantic.first_divergence.as_ref().map(|item| item.expected_choice_id.clone()),
        Some("run-a".to_string())
    );
}

#[test]
fn replay_comparison_detects_selected_and_eligible_choice_metadata_divergence() {
    // r[verify molten.fabric_simulation.collision_free_workload_and_complete_comparison]
    let choice = EligibleChoice {
        kind: SchedulerChoiceKind::Runnable,
        choice_id: "run-a".to_string(),
        node_id: "node-a".to_string(),
        generation: TEST_GENERATION,
        ready_at_tick: FIRST_READY_TICK,
    };
    let other = EligibleChoice {
        choice_id: "run-b".to_string(),
        ..choice.clone()
    };
    let expected = [SchedulerChoiceRecord {
        position: 0,
        virtual_tick: SECOND_READY_TICK,
        eligible: vec![choice.clone(), other.clone()],
        selected: choice.clone(),
        semantic_output_ref: content_ref('e'),
    }];
    let mut kind = expected.clone();
    kind[0].selected.kind = SchedulerChoiceKind::TimerFire;
    let mut node = expected.clone();
    node[0].selected.node_id = "node-b".to_string();
    let mut ready = expected.clone();
    ready[0].selected.ready_at_tick = SECOND_READY_TICK;
    let mut eligible_metadata = expected.clone();
    eligible_metadata[0].eligible[1].node_id = "node-b".to_string();
    let mut eligible_set = expected.clone();
    eligible_set[0].eligible[1].choice_id = "run-c".to_string();

    assert!(compare_replay(&expected, &expected).matches);
    for (actual, field) in [
        (kind, "choice-kind"),
        (node, "node-id"),
        (ready, "ready-at-tick"),
        (eligible_metadata, "eligible-metadata"),
        (eligible_set, "eligible-set"),
    ] {
        let comparison = compare_replay(&expected, &actual);
        assert!(!comparison.matches, "{field} divergence must be detected");
        assert_eq!(
            comparison.first_divergence.map(|divergence| divergence.diagnostic),
            Some(format!("scheduler record diverged at {field}"))
        );
    }
}
