fn acquire_deploy_lock(
    state: &mut crate::replicated::ReplicatedControlState,
    index_and_term: (u64, u64),
    owner: &str,
    lease_and_now: (u64, u64),
) -> (crate::replicated::RaftFenceToken, u64) {
    assert!(!owner.is_empty());
    assert!(lease_and_now.0 > 0);
    let grant = state
        .apply_committed(
            crate::replicated::LogEntryPosition {
                log_index: index_and_term.0,
                term: index_and_term.1,
            },
            crate::replicated::ReplicatedControlCommand::AcquireLock {
                key: "deploy:aspen2".into(),
                owner: owner.into(),
                lease_ticks: lease_and_now.0,
                now_tick: lease_and_now.1,
            },
        )
        .expect("acquire lock");
    match grant {
        crate::replicated::ReplicatedControlOutcome::LockGranted {
            fence,
            lease_expires_tick,
            ..
        } => (fence, lease_expires_tick),
        other => panic!("unexpected outcome: {other:?}"),
    }
}

fn verify_active_lock_rejection_and_expiry(
    state: &mut crate::replicated::ReplicatedControlState,
    fence_a: crate::replicated::RaftFenceToken,
) {
    assert!(matches!(
        state.apply_committed(
            crate::replicated::LogEntryPosition { log_index: 2, term: 1 },
            crate::replicated::ReplicatedControlCommand::AcquireLock {
                key: "deploy:aspen2".into(),
                owner: "node-b".into(),
                lease_ticks: 50,
                now_tick: 149,
            }
        ),
        Err(crate::replicated::ReplicatedControlError::LockHeldByOther { .. })
    ));
    assert_eq!(state.logical_tick, 100);

    assert!(matches!(
        state.apply_committed(
            crate::replicated::LogEntryPosition { log_index: 2, term: 1 },
            crate::replicated::ReplicatedControlCommand::RenewLock {
                key: "deploy:aspen2".into(),
                owner: "node-b".into(),
                fence: fence_a,
                lease_ticks: 50,
                now_tick: u64::MAX,
            }
        ),
        Err(crate::replicated::ReplicatedControlError::InvalidField("lock.lease_ticks"))
    ));
    assert!(matches!(
        state.apply_committed(
            crate::replicated::LogEntryPosition { log_index: 2, term: 1 },
            crate::replicated::ReplicatedControlCommand::RenewLock {
                key: "deploy:aspen2".into(),
                owner: "node-b".into(),
                fence: fence_a,
                lease_ticks: 1,
                now_tick: u64::MAX - 1,
            }
        ),
        Err(crate::replicated::ReplicatedControlError::LockNotHeld(_))
    ));
    assert_eq!(state.logical_tick, 100);
    assert!(state.locks.contains_key("deploy:aspen2"));

    assert!(matches!(
        state.apply_committed(
            crate::replicated::LogEntryPosition { log_index: 2, term: 1 },
            crate::replicated::ReplicatedControlCommand::ExpireTick { now_tick: 99 }
        ),
        Err(crate::replicated::ReplicatedControlError::TickRegression {
            current_tick: 100,
            presented_tick: 99,
        })
    ));

    let expired = state
        .apply_committed(
            crate::replicated::LogEntryPosition { log_index: 2, term: 1 },
            crate::replicated::ReplicatedControlCommand::ExpireTick { now_tick: 150 },
        )
        .expect("expire at tick 150");
    match expired {
        crate::replicated::ReplicatedControlOutcome::TickExpired(summary) => {
            assert_eq!(summary.expired_locks, vec!["deploy:aspen2".to_string()]);
            assert_eq!(summary.total_expired(), 1);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
}

fn verify_stale_fence_and_monotonic_index_rejections(
    state: &mut crate::replicated::ReplicatedControlState,
    fence_a: crate::replicated::RaftFenceToken,
    fence_b: crate::replicated::RaftFenceToken,
) {
    let pos4 = crate::replicated::LogEntryPosition { log_index: 4, term: 2 };
    let pos5 = crate::replicated::LogEntryPosition { log_index: 5, term: 1 };
    let lock_res = crate::replicated::lock_resource_key("deploy:aspen2");
    let stale_err = Err(crate::replicated::ReplicatedControlError::StaleFenceToken {
        resource: lock_res.clone(),
        expected: fence_b,
        presented: fence_a,
    });
    assert_eq!(
        state.apply_committed(pos4, crate::replicated::ReplicatedControlCommand::RenewLock {
            key: "deploy:aspen2".into(),
            owner: "node-a".into(),
            fence: fence_a,
            lease_ticks: 50,
            now_tick: 160,
        }),
        stale_err
    );
    assert_eq!(
        state.apply_committed(pos4, crate::replicated::ReplicatedControlCommand::ReleaseLock {
            key: "deploy:aspen2".into(),
            owner: "node-a".into(),
            fence: fence_a,
        }),
        stale_err
    );
    assert!(matches!(
        state.apply_committed(pos4, crate::replicated::ReplicatedControlCommand::CounterAdd {
            key: "deploy-count".into(),
            delta: 1,
            fence_resource: Some((lock_res.clone(), fence_a)),
        }),
        Err(crate::replicated::ReplicatedControlError::StaleFenceToken { .. })
    ));
    let updated = state
        .apply_committed(pos4, crate::replicated::ReplicatedControlCommand::CounterAdd {
            key: "deploy-count".into(),
            delta: 1,
            fence_resource: Some((lock_res, fence_b)),
        })
        .expect("fenced counter write succeeds");
    assert_eq!(updated, crate::replicated::ReplicatedControlOutcome::CounterUpdated {
        key: "deploy-count".into(),
        value: 1,
    });
    assert!(matches!(
        state.apply_committed(pos4, crate::replicated::ReplicatedControlCommand::ExpireTick { now_tick: 165 }),
        Err(crate::replicated::ReplicatedControlError::NonMonotonicLogIndex { .. })
    ));
    assert!(matches!(
        state.apply_committed(pos5, crate::replicated::ReplicatedControlCommand::ExpireTick { now_tick: 165 }),
        Err(crate::replicated::ReplicatedControlError::TermRegression { .. })
    ));
}

#[test]
fn locks_reject_stale_fences_and_expire_deterministically_by_logical_tick() {
    let mut state = crate::replicated::ReplicatedControlState::new();
    let (fence_a, lease_expires_tick) = acquire_deploy_lock(&mut state, (1, 1), "node-a", (50, 100));
    assert_eq!(lease_expires_tick, 150);

    verify_active_lock_rejection_and_expiry(&mut state, fence_a);

    let (fence_b, _) = acquire_deploy_lock(&mut state, (3, 2), "node-b", (60, 155));
    assert!(fence_b > fence_a, "new fence must strictly exceed prior fence");

    verify_stale_fence_and_monotonic_index_rejections(&mut state, fence_a, fence_b);
}
