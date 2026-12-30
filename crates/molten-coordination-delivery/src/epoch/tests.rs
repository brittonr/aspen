use super::*;

fn assert_zero_and_overflow_denials(guard: &mut DeliveryFenceGuard, fence1: DeliveryFenceToken) {
    assert!(matches!(
        guard.claim(DeliveryClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-2",
            consumer_id: "worker-c",
            fence: DeliveryFenceToken::ZERO,
            lease_ticks: 10,
            now_tick: 140,
        }),
        Err(DeliveryFenceError::StaleFence { .. })
    ));
    assert!(matches!(
        guard.claim(DeliveryClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-2",
            consumer_id: "worker-c",
            fence: fence1,
            lease_ticks: 10,
            now_tick: u64::MAX,
        }),
        Err(DeliveryFenceError::EmptyField("lease_ticks"))
    ));
    assert!(matches!(
        guard.complete("jobs-q", "item-2", "worker-c", fence1, u64::MAX),
        Err(DeliveryFenceError::ClaimNotFound { .. })
    ));
    assert_eq!(guard.logical_tick(), 135);
}

#[test]
fn delivery_fence_guard_blocks_stale_workers_after_lease_takeover() {
    let mut guard = DeliveryFenceGuard::new();
    let fence1 = DeliveryFenceToken {
        term: 1,
        log_index: 5,
        sequence: 1,
    };
    let fence2 = DeliveryFenceToken {
        term: 2,
        log_index: 9,
        sequence: 2,
    };

    let c1 = guard
        .claim(DeliveryClaimInput {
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
        guard.claim(DeliveryClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-1",
            consumer_id: "worker-b",
            fence: fence2,
            lease_ticks: 20,
            now_tick: 110,
        }),
        Err(DeliveryFenceError::ClaimHeld { .. })
    ));

    let expired = guard.expire_claims(120).expect("expire claims");
    assert_eq!(expired.len(), 1);
    guard
        .claim(DeliveryClaimInput {
            queue_id: "jobs-q",
            item_ref: "item-1",
            consumer_id: "worker-b",
            fence: fence2,
            lease_ticks: 30,
            now_tick: 125,
        })
        .expect("worker-b takes over");

    assert_eq!(
        guard.complete("jobs-q", "item-1", "worker-a", fence1, 130),
        Err(DeliveryFenceError::StaleFence {
            queue_id: "jobs-q".into(),
            item_ref: "item-1".into(),
            high_water: fence2,
            presented: fence1,
        })
    );

    let done = guard.complete("jobs-q", "item-1", "worker-b", fence2, 135).expect("worker-b completes");
    assert_eq!(done.consumer_id, "worker-b");
    assert!(guard.active_claim("jobs-q", "item-1").is_none());

    assert_zero_and_overflow_denials(&mut guard, fence1);
}
