fn acquire_deploy_lock(
    state: &mut crate::replicated::ReplicatedCoordinationState,
    index_and_term: (u64, u64),
    owner: &str,
    lease_and_now: (u64, u64),
) -> (crate::replicated::RaftFenceToken, u64) {
    let grant = state
        .apply_committed(
            index_and_term.0,
            index_and_term.1,
            crate::replicated::ReplicatedCoordinationCommand::AcquireLock {
                key: "deploy:aspen2".into(),
                owner: owner.into(),
                lease_ticks: lease_and_now.0,
                now_tick: lease_and_now.1,
            },
        )
        .expect("acquire lock");
    match grant {
        crate::replicated::ReplicatedCoordinationOutcome::LockGranted {
            fence,
            lease_expires_tick,
            ..
        } => (fence, lease_expires_tick),
        other => panic!("unexpected outcome: {other:?}"),
    }
}

fn verify_active_lock_rejection_and_expiry(
    state: &mut crate::replicated::ReplicatedCoordinationState,
    fence_a: crate::replicated::RaftFenceToken,
) {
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

    assert!(matches!(
        state.apply_committed(2, 1, crate::replicated::ReplicatedCoordinationCommand::ExpireTick { now_tick: 99 }),
        Err(crate::replicated::ReplicatedCoordinationError::TickRegression {
            current_tick: 100,
            presented_tick: 99,
        })
    ));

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
}

fn verify_stale_fence_and_monotonic_index_rejections(
    state: &mut crate::replicated::ReplicatedCoordinationState,
    fence_a: crate::replicated::RaftFenceToken,
    fence_b: crate::replicated::RaftFenceToken,
) {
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
fn locks_reject_stale_fences_and_expire_deterministically_by_logical_tick() {
    let mut state = crate::replicated::ReplicatedCoordinationState::new();
    let (fence_a, lease_expires_tick) = acquire_deploy_lock(&mut state, (1, 1), "node-a", (50, 100));
    assert_eq!(lease_expires_tick, 150);

    verify_active_lock_rejection_and_expiry(&mut state, fence_a);

    let (fence_b, _) = acquire_deploy_lock(&mut state, (3, 2), "node-b", (60, 155));
    assert!(fence_b > fence_a, "new fence must strictly exceed prior fence");

    verify_stale_fence_and_monotonic_index_rejections(&mut state, fence_a, fence_b);
}
