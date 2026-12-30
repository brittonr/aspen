fn assert_fenced_counter_stale(
    state: &mut crate::replicated::ReplicatedCoordinationState,
    log_index: u64,
    res: &str,
    fence: crate::replicated::RaftFenceToken,
) {
    assert!(matches!(
        state.apply_committed(log_index, 1, crate::replicated::ReplicatedCoordinationCommand::CounterAdd {
            key: "rotations".into(),
            delta: 1,
            fence_resource: Some((res.to_owned(), fence)),
        }),
        Err(crate::replicated::ReplicatedCoordinationError::StaleFenceToken { .. })
    ));
}

#[test]
fn fencing_rejects_forged_future_tokens_and_released_or_expired_tokens() {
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
    assert_fenced_counter_stale(&mut state, 2, &res, forged);

    // 2. Release lock -> previously valid fence token MUST now be rejected on fenced CounterAdd!
    state
        .apply_committed(2, 1, crate::replicated::ReplicatedCoordinationCommand::ReleaseLock {
            key: "vault:rotate".into(),
            owner: "node-a".into(),
            fence,
        })
        .expect("release lock");
    assert_fenced_counter_stale(&mut state, 3, &res, fence);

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
    assert_fenced_counter_stale(&mut state, 5, &res, fence2);
}
