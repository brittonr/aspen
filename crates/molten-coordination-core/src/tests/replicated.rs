//! Positive and negative tests for `crate::replicated` (Raft-replicated mutex locks, TTL leases,
//! semaphores, counters, leader elections, stale fence rejection, and deterministic snapshot
//! roundtrip).

#[test]
fn replicated_locks_reject_stale_fences_and_expire_deterministically_by_logical_tick() {
    let mut state = crate::replicated::ReplicatedCoordinationState::new();

    // Node A acquires mutex lock at tick 100 with lease 50 (expires at tick 150).
    let grant_a = state
        .apply_committed(1, 1, crate::replicated::ReplicatedCoordinationCommand::AcquireLock {
            key: "deploy:aspen2".into(),
            owner: "node-a".into(),
            lease_ticks: 50,
            now_tick: 100,
        })
        .expect("node-a acquires lock");
    let fence_a = match grant_a {
        crate::replicated::ReplicatedCoordinationOutcome::LockGranted {
            fence,
            lease_expires_tick,
            ..
        } => {
            assert_eq!(lease_expires_tick, 150);
            fence
        }
        other => panic!("unexpected outcome: {other:?}"),
    };

    // Node B cannot steal the lock while lease is active at tick 149, AND logical_tick is NOT
    // poisoned by the rejected call (remains 100!).
    assert!(matches!(
        state.apply_committed(2, 1, crate::replicated::ReplicatedCoordinationCommand::AcquireLock {
            key: "deploy:aspen2".into(),
            owner: "node-b".into(),
            lease_ticks: 50,
            now_tick: 149,
        }),
        Err(crate::replicated::ReplicatedCoordinationError::LockHeldByOther { .. })
    ));
    assert_eq!(state.logical_tick, 100);

    // Rejected RenewLock passing now_tick = u64::MAX MUST NOT poison logical_tick or reap locks.
    assert!(matches!(
        state.apply_committed(2, 1, crate::replicated::ReplicatedCoordinationCommand::RenewLock {
            key: "deploy:aspen2".into(),
            owner: "node-b".into(),
            fence: fence_a,
            lease_ticks: 50,
            now_tick: u64::MAX,
        }),
        Err(crate::replicated::ReplicatedCoordinationError::InvalidField("lock.lease_ticks"))
    ));
    assert!(matches!(
        state.apply_committed(2, 1, crate::replicated::ReplicatedCoordinationCommand::RenewLock {
            key: "deploy:aspen2".into(),
            owner: "node-b".into(),
            fence: fence_a,
            lease_ticks: 1,
            now_tick: u64::MAX - 1,
        }),
        Err(crate::replicated::ReplicatedCoordinationError::LockNotHeld(_))
    ));
    assert_eq!(state.logical_tick, 100);
    assert!(state.locks.contains_key("deploy:aspen2"));

    // Logical tick regression is strictly forbidden.
    assert!(matches!(
        state.apply_committed(2, 1, crate::replicated::ReplicatedCoordinationCommand::ExpireTick { now_tick: 99 }),
        Err(crate::replicated::ReplicatedCoordinationError::TickRegression {
            current_tick: 100,
            presented_tick: 99,
        })
    ));

    // At tick 150, explicit ExpireTick reaps Node A's lock deterministically.
    let expired = state
        .apply_committed(2, 1, crate::replicated::ReplicatedCoordinationCommand::ExpireTick { now_tick: 150 })
        .expect("expire at tick 150");
    match expired {
        crate::replicated::ReplicatedCoordinationOutcome::TickExpired(summary) => {
            assert_eq!(summary.expired_locks, vec!["deploy:aspen2".to_string()]);
            assert_eq!(summary.total_expired(), 1);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }

    // Node B acquires the lock at term 2, index 3 -> strictly higher monotonic fence token.
    let grant_b = state
        .apply_committed(3, 2, crate::replicated::ReplicatedCoordinationCommand::AcquireLock {
            key: "deploy:aspen2".into(),
            owner: "node-b".into(),
            lease_ticks: 60,
            now_tick: 155,
        })
        .expect("node-b acquires lock after expiry");
    let fence_b = match grant_b {
        crate::replicated::ReplicatedCoordinationOutcome::LockGranted { fence, .. } => fence,
        other => panic!("unexpected outcome: {other:?}"),
    };
    assert!(fence_b > fence_a, "new fence must strictly exceed prior fence");

    // Stale Node A attempting to renew, release, or write a fenced counter MUST be rejected!
    assert_eq!(
        state.apply_committed(4, 2, crate::replicated::ReplicatedCoordinationCommand::RenewLock {
            key: "deploy:aspen2".into(),
            owner: "node-a".into(),
            fence: fence_a,
            lease_ticks: 50,
            now_tick: 160,
        }),
        Err(crate::replicated::ReplicatedCoordinationError::StaleFenceToken {
            resource: crate::replicated::lock_resource_key("deploy:aspen2"),
            expected: fence_b,
            presented: fence_a,
        })
    );
    assert_eq!(
        state.apply_committed(4, 2, crate::replicated::ReplicatedCoordinationCommand::ReleaseLock {
            key: "deploy:aspen2".into(),
            owner: "node-a".into(),
            fence: fence_a,
        }),
        Err(crate::replicated::ReplicatedCoordinationError::StaleFenceToken {
            resource: crate::replicated::lock_resource_key("deploy:aspen2"),
            expected: fence_b,
            presented: fence_a,
        })
    );
    assert!(matches!(
        state.apply_committed(4, 2, crate::replicated::ReplicatedCoordinationCommand::CounterAdd {
            key: "deploy-count".into(),
            delta: 1,
            fence_resource: Some((crate::replicated::lock_resource_key("deploy:aspen2"), fence_a)),
        }),
        Err(crate::replicated::ReplicatedCoordinationError::StaleFenceToken { .. })
    ));

    // Current holder Node B with fence_b succeeds on fenced counter update and release.
    let updated = state
        .apply_committed(4, 2, crate::replicated::ReplicatedCoordinationCommand::CounterAdd {
            key: "deploy-count".into(),
            delta: 1,
            fence_resource: Some((crate::replicated::lock_resource_key("deploy:aspen2"), fence_b)),
        })
        .expect("fenced counter write succeeds");
    assert_eq!(updated, crate::replicated::ReplicatedCoordinationOutcome::CounterUpdated {
        key: "deploy-count".into(),
        value: 1,
    });

    // Non-monotonic Raft log index or term regression is strictly rejected.
    assert!(matches!(
        state.apply_committed(4, 2, crate::replicated::ReplicatedCoordinationCommand::ExpireTick { now_tick: 165 }),
        Err(crate::replicated::ReplicatedCoordinationError::NonMonotonicLogIndex { .. })
    ));
    assert!(matches!(
        state.apply_committed(5, 1, crate::replicated::ReplicatedCoordinationCommand::ExpireTick { now_tick: 165 }),
        Err(crate::replicated::ReplicatedCoordinationError::TermRegression { .. })
    ));
}

#[test]
fn replicated_semaphores_counters_elections_and_snapshot_roundtrip_are_byte_identical() {
    let mut state = crate::replicated::ReplicatedCoordinationState::new();

    // Semaphore: capacity 3, two holders take 2 + 1 permits; third holder denied.
    state
        .apply_committed(1, 1, crate::replicated::ReplicatedCoordinationCommand::CreateSemaphore {
            key: "gpu-slots".into(),
            capacity: 3,
        })
        .expect("create semaphore");
    let sem_a = state
        .apply_committed(2, 1, crate::replicated::ReplicatedCoordinationCommand::AcquireSemaphore {
            key: "gpu-slots".into(),
            holder: "worker-1".into(),
            permits: 2,
            lease_ticks: 40,
            now_tick: 10,
        })
        .expect("worker-1 takes 2 permits");
    let fence_w1 = match sem_a {
        crate::replicated::ReplicatedCoordinationOutcome::SemaphoreGranted { fence, .. } => fence,
        other => panic!("unexpected outcome: {other:?}"),
    };
    state
        .apply_committed(3, 1, crate::replicated::ReplicatedCoordinationCommand::AcquireSemaphore {
            key: "gpu-slots".into(),
            holder: "worker-2".into(),
            permits: 1,
            lease_ticks: 100,
            now_tick: 10,
        })
        .expect("worker-2 takes 1 permit");
    assert_eq!(
        state.apply_committed(4, 1, crate::replicated::ReplicatedCoordinationCommand::AcquireSemaphore {
            key: "gpu-slots".into(),
            holder: "worker-3".into(),
            permits: 1,
            lease_ticks: 40,
            now_tick: 20,
        }),
        Err(crate::replicated::ReplicatedCoordinationError::InsufficientPermits {
            key: "gpu-slots".into(),
            requested: 1,
            available: 0,
        })
    );

    // Leader election + CAS counter.
    let elected = state
        .apply_committed(4, 1, crate::replicated::ReplicatedCoordinationCommand::CampaignLeader {
            group: "scheduler-leader".into(),
            candidate: "aspen1".into(),
            lease_ticks: 30,
            now_tick: 20,
        })
        .expect("aspen1 elected");
    let leader_fence = match elected {
        crate::replicated::ReplicatedCoordinationOutcome::LeaderElected { fence, .. } => fence,
        other => panic!("unexpected outcome: {other:?}"),
    };
    assert!(
        state
            .validate_fence(&crate::replicated::election_resource_key("scheduler-leader"), leader_fence)
            .is_ok()
    );
    assert!(
        state
            .validate_fence(
                &crate::replicated::election_resource_key("scheduler-leader"),
                crate::replicated::RaftFenceToken::ZERO
            )
            .is_err()
    );

    state
        .apply_committed(5, 1, crate::replicated::ReplicatedCoordinationCommand::CounterCompareAndSwap {
            key: "epoch".into(),
            expected: 0,
            next: 7,
        })
        .expect("CAS 0 -> 7");
    assert_eq!(
        state.apply_committed(6, 1, crate::replicated::ReplicatedCoordinationCommand::CounterCompareAndSwap {
            key: "epoch".into(),
            expected: 0,
            next: 8,
        }),
        Err(crate::replicated::ReplicatedCoordinationError::CompareAndSwapMismatch {
            key: "epoch".into(),
            expected: 0,
            actual: 7,
        })
    );

    // Snapshot encode -> decode roundtrip produces byte-identical state and digest.
    let bytes = state.encode_canonical();
    let hash_before = state.state_hash();
    let mut restored =
        crate::replicated::ReplicatedCoordinationState::decode_canonical(&bytes).expect("decode snapshot");
    assert_eq!(restored, state);
    assert_eq!(restored.state_hash(), hash_before);
    assert_eq!(restored.encode_canonical(), bytes);

    // After restore, advancing tick to 50 expires worker-1's semaphore permits and aspen1's leader
    // lease, allowing worker-3 and aspen2 to take over cleanly!
    let summary = restored
        .apply_committed(6, 2, crate::replicated::ReplicatedCoordinationCommand::ExpireTick { now_tick: 50 })
        .expect("expire after restore");
    match summary {
        crate::replicated::ReplicatedCoordinationOutcome::TickExpired(exp) => {
            assert_eq!(exp.expired_semaphore_holders, vec![("gpu-slots".into(), "worker-1".into())]);
            assert_eq!(exp.expired_elections, vec!["scheduler-leader".to_string()]);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }

    // Stale worker-1 cannot release expired semaphore grant.
    assert!(matches!(
        restored.apply_committed(7, 2, crate::replicated::ReplicatedCoordinationCommand::ReleaseSemaphore {
            key: "gpu-slots".into(),
            holder: "worker-1".into(),
            fence: fence_w1,
        }),
        Err(crate::replicated::ReplicatedCoordinationError::SemaphoreGrantNotFound { .. })
    ));

    // New leader aspen2 takes over with a strictly higher fence token; stale aspen1 is rejected.
    let new_leader = restored
        .apply_committed(7, 2, crate::replicated::ReplicatedCoordinationCommand::CampaignLeader {
            group: "scheduler-leader".into(),
            candidate: "aspen2".into(),
            lease_ticks: 60,
            now_tick: 55,
        })
        .expect("aspen2 takes over");
    let aspen2_fence = match new_leader {
        crate::replicated::ReplicatedCoordinationOutcome::LeaderElected { fence, .. } => fence,
        other => panic!("unexpected outcome: {other:?}"),
    };
    assert!(aspen2_fence > leader_fence);
    assert!(matches!(
        restored.apply_committed(8, 2, crate::replicated::ReplicatedCoordinationCommand::StepDownLeader {
            group: "scheduler-leader".into(),
            leader: "aspen1".into(),
            fence: leader_fence,
        }),
        Err(crate::replicated::ReplicatedCoordinationError::StaleFenceToken { .. })
    ));
}

#[test]
fn replicated_fencing_rejects_forged_future_tokens_and_released_or_expired_tokens() {
    let mut state = crate::replicated::ReplicatedCoordinationState::new();
    let grant = state
        .apply_committed(1, 1, crate::replicated::ReplicatedCoordinationCommand::AcquireLock {
            key: "vault:rotate".into(),
            owner: "node-a".into(),
            lease_ticks: 50,
            now_tick: 100,
        })
        .expect("acquire lock");
    let fence = match grant {
        crate::replicated::ReplicatedCoordinationOutcome::LockGranted { fence, .. } => fence,
        other => panic!("unexpected outcome: {other:?}"),
    };
    let res = crate::replicated::lock_resource_key("vault:rotate");

    // 1. Forged future fence token (u64::MAX, ...) MUST be rejected on validate_fence & CounterAdd!
    let forged = crate::replicated::RaftFenceToken {
        term: u64::MAX,
        log_index: u64::MAX,
        sequence: u64::MAX,
    };
    assert_eq!(
        state.validate_fence(&res, forged),
        Err(crate::replicated::ReplicatedCoordinationError::StaleFenceToken {
            resource: res.clone(),
            expected: fence,
            presented: forged,
        })
    );
    assert!(matches!(
        state.apply_committed(2, 1, crate::replicated::ReplicatedCoordinationCommand::CounterAdd {
            key: "rotations".into(),
            delta: 1,
            fence_resource: Some((res.clone(), forged)),
        }),
        Err(crate::replicated::ReplicatedCoordinationError::StaleFenceToken { .. })
    ));

    // 2. Release lock -> previously valid fence token MUST now be rejected on fenced CounterAdd!
    state
        .apply_committed(2, 1, crate::replicated::ReplicatedCoordinationCommand::ReleaseLock {
            key: "vault:rotate".into(),
            owner: "node-a".into(),
            fence,
        })
        .expect("release lock");
    assert!(matches!(
        state.apply_committed(3, 1, crate::replicated::ReplicatedCoordinationCommand::CounterAdd {
            key: "rotations".into(),
            delta: 1,
            fence_resource: Some((res.clone(), fence)),
        }),
        Err(crate::replicated::ReplicatedCoordinationError::StaleFenceToken { .. })
    ));

    // 3. Re-acquire lock, then let it expire via ExpireTick -> dead token MUST fail closed!
    let grant2 = state
        .apply_committed(3, 1, crate::replicated::ReplicatedCoordinationCommand::AcquireLock {
            key: "vault:rotate".into(),
            owner: "node-b".into(),
            lease_ticks: 20,
            now_tick: 110,
        })
        .expect("re-acquire lock");
    let fence2 = match grant2 {
        crate::replicated::ReplicatedCoordinationOutcome::LockGranted { fence, .. } => fence,
        other => panic!("unexpected outcome: {other:?}"),
    };
    state
        .apply_committed(4, 1, crate::replicated::ReplicatedCoordinationCommand::ExpireTick { now_tick: 130 })
        .expect("expire lock at 130");
    assert!(matches!(
        state.apply_committed(5, 1, crate::replicated::ReplicatedCoordinationCommand::CounterAdd {
            key: "rotations".into(),
            delta: 1,
            fence_resource: Some((res, fence2)),
        }),
        Err(crate::replicated::ReplicatedCoordinationError::StaleFenceToken { .. })
    ));
}
