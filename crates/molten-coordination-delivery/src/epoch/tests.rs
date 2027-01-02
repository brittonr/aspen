use super::*;

fn assert_zero_and_overflow_denials(guard: &mut FenceGuard, fence1: FenceToken) {
    assert!(matches!(
        guard.claim(ClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-2",
            consumer_id: "worker-c",
            fence: FenceToken::ZERO,
            lease_ticks: 10,
            now_tick: 140,
        }),
        Err(FenceError::StaleFence { .. })
    ));
    assert!(matches!(
        guard.claim(ClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-2",
            consumer_id: "worker-c",
            fence: fence1,
            lease_ticks: 10,
            now_tick: u64::MAX,
        }),
        Err(FenceError::EmptyField("lease_ticks"))
    ));
    assert!(matches!(
        guard.complete(CompleteClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-2",
            consumer_id: "worker-c",
            fence: fence1,
            now_tick: u64::MAX,
        }),
        Err(FenceError::ClaimNotFound { .. })
    ));
    assert_eq!(guard.logical_tick(), 135);
}

#[test]
fn fence_guard_blocks_stale_workers_after_lease_takeover() {
    let mut guard = FenceGuard::new();
    let fence1 = FenceToken {
        term: 1,
        log_index: 5,
        sequence: 1,
    };
    let fence2 = FenceToken {
        term: 2,
        log_index: 9,
        sequence: 2,
    };

    let c1 = guard
        .claim(ClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-1",
            consumer_id: "worker-a",
            fence: fence1,
            lease_ticks: 20,
            now_tick: 100,
        })
        .expect("worker-a claims item-1");
    assert_eq!(c1.lease_until_tick, 120);

    assert!(matches!(
        guard.claim(ClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-1",
            consumer_id: "worker-b",
            fence: fence2,
            lease_ticks: 20,
            now_tick: 110,
        }),
        Err(FenceError::ClaimHeld { .. })
    ));

    let expired = guard.expire_claims(120).expect("expire claims");
    assert_eq!(expired.len(), 1);
    guard
        .claim(ClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-1",
            consumer_id: "worker-b",
            fence: fence2,
            lease_ticks: 30,
            now_tick: 125,
        })
        .expect("worker-b takes over");

    assert_eq!(
        guard.complete(CompleteClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-1",
            consumer_id: "worker-a",
            fence: fence1,
            now_tick: 130,
        }),
        Err(FenceError::StaleFence {
            queue_id: "jobs-q".into(),
            item_ref: "item-1".into(),
            high_water: fence2,
            presented: fence1,
        })
    );

    let done = guard
        .complete(CompleteClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-1",
            consumer_id: "worker-b",
            fence: fence2,
            now_tick: 135,
        })
        .expect("worker-b completes");
    assert_eq!(done.consumer_id, "worker-b");
    assert!(
        guard
            .active_claim(FencedItemKey {
                queue_id: "jobs-q",
                item_ref: "item-1",
            })
            .is_none()
    );

    assert_zero_and_overflow_denials(&mut guard, fence1);
}
