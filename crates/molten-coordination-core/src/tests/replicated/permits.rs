fn setup_semaphores_and_election(
    state: &mut crate::replicated::ReplicatedCoordinationState,
) -> (crate::replicated::RaftFenceToken, crate::replicated::RaftFenceToken) {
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
    (fence_w1, leader_fence)
}

fn verify_restored_expiry_and_failover(
    restored: &mut crate::replicated::ReplicatedCoordinationState,
    fence_w1: crate::replicated::RaftFenceToken,
    leader_fence: crate::replicated::RaftFenceToken,
) {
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

    assert!(matches!(
        restored.apply_committed(7, 2, crate::replicated::ReplicatedCoordinationCommand::ReleaseSemaphore {
            key: "gpu-slots".into(),
            holder: "worker-1".into(),
            fence: fence_w1,
        }),
        Err(crate::replicated::ReplicatedCoordinationError::SemaphoreGrantNotFound { .. })
    ));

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
fn semaphores_counters_elections_and_snapshot_roundtrip_are_byte_identical() {
    let mut state = crate::replicated::ReplicatedCoordinationState::new();
    let (fence_w1, leader_fence) = setup_semaphores_and_election(&mut state);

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

    let bytes = state.encode_canonical();
    let hash_before = state.state_hash();
    let mut restored =
        crate::replicated::ReplicatedCoordinationState::decode_canonical(&bytes).expect("decode snapshot");
    assert_eq!(restored, state);
    assert_eq!(restored.state_hash(), hash_before);
    assert_eq!(restored.encode_canonical(), bytes);

    verify_restored_expiry_and_failover(&mut restored, fence_w1, leader_fence);
}
