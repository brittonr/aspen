use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn transactional_reference_engine_applies_commit_and_preserves_state_on_conflict() {
    let state = initial_reference_state(crate::fabric::ReferenceSystemKind::TransactionalKeyValue);
    let commit = ReferenceServiceOperation::TransactionalKeyValue(TransactionalKeyValueOperation::Commit {
        expected_version: initial_transaction_version(),
        writes: vec![("key-a".to_string(), content_ref('a'))],
    });
    let applied = apply_reference_operation(&state, &commit).expect("first commit");
    let conflict = ReferenceServiceOperation::TransactionalKeyValue(TransactionalKeyValueOperation::Commit {
        expected_version: initial_transaction_version(),
        writes: vec![("key-b".to_string(), content_ref('b'))],
    });
    let denied = apply_reference_operation(&applied.next, &conflict).expect("conflict is an explicit outcome");

    assert_eq!(applied.decision, ReferenceTransitionDecision::Applied);
    assert_eq!(denied.decision, ReferenceTransitionDecision::Conflict);
    assert_eq!(denied.next, applied.next);
    let ReferenceServiceState::TransactionalKeyValue(applied_state) = applied.next else {
        panic!("transaction state expected");
    };
    assert_eq!(applied_state.version, FIRST_STATE_VERSION);
    assert_eq!(applied_state.values.get("key-a"), Some(&content_ref('a')));
}

#[test]
fn replicated_log_reference_engine_enforces_offsets_and_retention_boundary() {
    let state = initial_reference_state(crate::fabric::ReferenceSystemKind::ReplicatedLog);
    let append = ReferenceServiceOperation::ReplicatedLog(ReplicatedLogOperation::Append {
        payload_ref: content_ref('a'),
    });
    let appended = apply_reference_operation(&state, &append).expect("append");
    let invalid_retention = ReferenceServiceOperation::ReplicatedLog(ReplicatedLogOperation::RetainFrom {
        sequence: FIRST_LOG_OFFSET,
    });
    let denied = apply_reference_operation(&appended.next, &invalid_retention)
        .expect_err("retention before replication must deny");
    let replicated = apply_reference_operation(
        &appended.next,
        &ReferenceServiceOperation::ReplicatedLog(ReplicatedLogOperation::ReplicateThrough {
            sequence: FIRST_REPLICATED_OFFSET,
        }),
    )
    .expect("replication");
    let retained =
        apply_reference_operation(&replicated.next, &invalid_retention).expect("retention after replication");

    assert!(matches!(denied, ReferenceServiceIssue::RetentionBeyondReplication { .. }));
    assert_eq!(retained.decision, ReferenceTransitionDecision::Applied);
}

#[test]
fn distributed_scheduler_reference_engine_denies_wrong_owner_and_double_completion() {
    let initial = initial_reference_state(crate::fabric::ReferenceSystemKind::DistributedScheduler);
    let submitted = apply_reference_operation(
        &initial,
        &ReferenceServiceOperation::DistributedScheduler(DistributedSchedulerOperation::Submit {
            job_id: "job-a".to_string(),
        }),
    )
    .expect("submit");
    let leased = apply_reference_operation(
        &submitted.next,
        &ReferenceServiceOperation::DistributedScheduler(DistributedSchedulerOperation::Lease {
            job_id: "job-a".to_string(),
            owner: "worker-a".to_string(),
        }),
    )
    .expect("lease");
    let wrong_owner = apply_reference_operation(
        &leased.next,
        &ReferenceServiceOperation::DistributedScheduler(DistributedSchedulerOperation::Complete {
            job_id: "job-a".to_string(),
            owner: "worker-b".to_string(),
            completion_ref: content_ref('a'),
            assignment_token: scheduler_assignment_token(AssignmentTokenInput {
                job_id: "job-a",
                owner: "worker-a",
                lease_epoch: 1,
            }),
        }),
    )
    .expect_err("wrong owner must deny");
    let completed = apply_reference_operation(
        &leased.next,
        &ReferenceServiceOperation::DistributedScheduler(DistributedSchedulerOperation::Complete {
            job_id: "job-a".to_string(),
            owner: "worker-a".to_string(),
            completion_ref: content_ref('a'),
            assignment_token: scheduler_assignment_token(AssignmentTokenInput {
                job_id: "job-a",
                owner: "worker-a",
                lease_epoch: 1,
            }),
        }),
    )
    .expect("authoritative completion");
    let duplicate = apply_reference_operation(
        &completed.next,
        &ReferenceServiceOperation::DistributedScheduler(DistributedSchedulerOperation::Complete {
            job_id: "job-a".to_string(),
            owner: "worker-a".to_string(),
            completion_ref: content_ref('b'),
            assignment_token: scheduler_assignment_token(AssignmentTokenInput {
                job_id: "job-a",
                owner: "worker-a",
                lease_epoch: 1,
            }),
        }),
    )
    .expect_err("double authoritative completion must deny");

    assert!(matches!(wrong_owner, ReferenceServiceIssue::LeaseOwnerMismatch { .. }));
    assert!(matches!(duplicate, ReferenceServiceIssue::DuplicateAuthoritativeCompletion(job) if job == "job-a"));
}

#[test]
fn scheduler_completion_rejects_a_stale_assignment_after_ownership_returns() {
    // r[verify molten.fabric_simulation.assignment_token]
    let returned = scheduler_owner_returns_state();
    let mut stale = scheduler_operations_to_owner_returns();
    stale.push(DistributedSchedulerOperation::Complete {
        job_id: "job-a".to_string(),
        owner: "worker-a".to_string(),
        completion_ref: content_ref('f'),
        assignment_token: scheduler_assignment_token(AssignmentTokenInput {
            job_id: "job-a",
            owner: "worker-a",
            lease_epoch: 1,
        }),
    });
    let denied = apply_reference_operation(
        &returned,
        &ReferenceServiceOperation::DistributedScheduler(stale.last().expect("stale completion").clone()),
    )
    .expect_err("epoch-1 completion must not complete the epoch-3 assignment");
    assert!(
        matches!(
            &denied,
            ReferenceServiceIssue::StaleAssignmentToken { job_id, expected_epoch }
                if job_id == "job-a" && *expected_epoch == 3
        ),
        "unexpected issue: {denied:?}"
    );
    let ReferenceServiceState::DistributedScheduler(state) = &returned else {
        panic!("scheduler state");
    };
    let job = &state.jobs["job-a"];
    assert_eq!(job.phase, ReferenceJobPhase::Leased);
    assert_eq!(job.lease_owner.as_deref(), Some("worker-a"));
    assert_eq!(job.lease_epoch, 3);
    assert!(job.authoritative_completion_ref.is_none());
}

#[test]
fn scheduler_completion_accepts_only_the_current_assignment_token() {
    // r[verify molten.fabric_simulation.assignment_token]
    let returned = scheduler_owner_returns_state();
    let current = scheduler_assignment_token(AssignmentTokenInput {
        job_id: "job-a",
        owner: "worker-a",
        lease_epoch: 3,
    });
    let completed = apply_reference_operation(
        &returned,
        &ReferenceServiceOperation::DistributedScheduler(DistributedSchedulerOperation::Complete {
            job_id: "job-a".to_string(),
            owner: "worker-a".to_string(),
            completion_ref: content_ref('c'),
            assignment_token: current.clone(),
        }),
    )
    .expect("current assignment completes");
    let duplicate = apply_reference_operation(
        &completed.next,
        &ReferenceServiceOperation::DistributedScheduler(DistributedSchedulerOperation::Complete {
            job_id: "job-a".to_string(),
            owner: "worker-a".to_string(),
            completion_ref: content_ref('d'),
            assignment_token: current,
        }),
    )
    .expect_err("token reuse after completion is a duplicate");
    assert!(matches!(
        duplicate,
        ReferenceServiceIssue::DuplicateAuthoritativeCompletion(job) if job == "job-a"
    ));
    let ReferenceServiceState::DistributedScheduler(state) = &completed.next else {
        panic!("scheduler state");
    };
    assert_eq!(state.jobs["job-a"].authoritative_completion_ref.as_deref(), Some(content_ref('c').as_str()));
}

#[test]
fn scheduler_assignment_tokens_bind_job_owner_and_epoch() {
    // r[verify molten.fabric_simulation.assignment_token]
    let base = scheduler_assignment_token(AssignmentTokenInput {
        job_id: "job-a",
        owner: "worker-a",
        lease_epoch: 1,
    });
    assert!(base.starts_with("blake3:"));
    assert_ne!(
        base,
        scheduler_assignment_token(AssignmentTokenInput {
            job_id: "job-b",
            owner: "worker-a",
            lease_epoch: 1,
        })
    );
    assert_ne!(
        base,
        scheduler_assignment_token(AssignmentTokenInput {
            job_id: "job-a",
            owner: "worker-b",
            lease_epoch: 1,
        })
    );
    assert_ne!(
        base,
        scheduler_assignment_token(AssignmentTokenInput {
            job_id: "job-a",
            owner: "worker-a",
            lease_epoch: 2,
        })
    );
}
