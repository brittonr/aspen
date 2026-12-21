//! Positive and negative tests for `DurableScheduleRegistry` (`DurableScheduleV1`,
//! `ScheduleTriggerClaim`, `ScheduleTickOutcome`, monotonic lease fencing, at-most-once execution,
//! failover takeover, and `SkipMissed` vs `RunLatestOnce` catch-up policies).

use std::collections::BTreeSet;

use super::*;

#[test]
fn durable_schedule_fires_slot_at_most_once_under_concurrent_claim_race_and_leader_failover() {
    let mut registry = DurableScheduleRegistry::new();
    let schedule = DurableScheduleV1::new_interval(
        "rising-tide:nightly-kvm",
        "aspen-verify-kvm",
        60,
        100,
        30,
        CatchUpPolicy::RunLatestOnce,
    )
    .expect("valid interval schedule");
    registry.register(schedule).expect("register schedule");

    // Tick 99 -> nothing due yet.
    let before = registry.tick(99).expect("tick 99");
    assert!(before.due_slots.is_empty());

    // Tick 100 -> slot 100 becomes due.
    let due = registry.tick(100).expect("tick 100");
    assert_eq!(due.due_slots.len(), 1);
    assert_eq!(due.due_slots[0].slot_epoch, 100);
    assert!(!due.due_slots[0].is_takeover);

    // Leader 1 (aspen1, term 1, index 10) wins the claim race for slot 100 (lease until 130).
    let claim1 = registry
        .claim_slot("rising-tide:nightly-kvm", 100, "aspen1", 1, 10, 100)
        .expect("aspen1 claims slot 100");
    assert_eq!(claim1.lease_until_tick, 130);
    assert_eq!(claim1.attempt, 1);

    // Concurrent claim race from aspen2 BEFORE lease expiry MUST fail even with a higher Raft fence!
    assert_eq!(
        registry.claim_slot("rising-tide:nightly-kvm", 100, "aspen2", 1, 11, 110),
        Err(DurableScheduleError::AlreadyClaimed {
            schedule_id: "rising-tide:nightly-kvm".into(),
            slot_epoch: 100,
            holder_node: "aspen1".into(),
            lease_until_tick: 130,
        })
    );

    // Simulated leader/worker crash on aspen1 -> lease expires at tick 130.
    let failover = registry.tick(130).expect("tick 130 expires lease");
    assert_eq!(failover.expired_claims.len(), 1);
    assert_eq!(failover.expired_claims[0].holder_node, "aspen1");
    assert_eq!(failover.due_slots.len(), 1);
    assert_eq!(failover.due_slots[0].slot_epoch, 100);
    assert!(failover.due_slots[0].is_takeover);

    // Stale fence (term 1, index 10) cannot re-claim after expiry.
    assert!(matches!(
        registry.claim_slot("rising-tide:nightly-kvm", 100, "aspen1", 1, 10, 131),
        Err(DurableScheduleError::StaleFenceToken { .. })
    ));

    // New leader/worker aspen2 (term 2, index 15) cleanly takes over slot 100.
    let claim2 = registry
        .claim_slot("rising-tide:nightly-kvm", 100, "aspen2", 2, 15, 131)
        .expect("aspen2 takes over slot 100");
    assert_eq!(claim2.attempt, 2);
    assert_eq!(claim2.lease_until_tick, 161);

    // Crashed aspen1 wakes up and tries to complete slot 100 with stale fence (1, 10) -> REJECTED!
    assert_eq!(
        registry.complete_slot("rising-tide:nightly-kvm", 100, "aspen1", 1, 10, Some("blake3:stale".into()), 135,),
        Err(DurableScheduleError::StaleFenceToken {
            schedule_id: "rising-tide:nightly-kvm".into(),
            required: (2, 15),
            presented: (1, 10),
        })
    );

    // Active aspen2 completes slot 100 cleanly.
    let receipt = registry
        .complete_slot("rising-tide:nightly-kvm", 100, "aspen2", 2, 15, Some("blake3:valid-receipt".into()), 136)
        .expect("aspen2 completes slot 100");
    assert_eq!(receipt.completed_by_node, "aspen2");
    assert!(registry.is_slot_completed("rising-tide:nightly-kvm", 100));

    // Any subsequent attempt to claim or complete slot 100 again is strictly rejected (at-most-once).
    assert_eq!(
        registry.claim_slot("rising-tide:nightly-kvm", 100, "aspen3", 3, 20, 140),
        Err(DurableScheduleError::SlotAlreadyCompleted {
            schedule_id: "rising-tide:nightly-kvm".into(),
            slot_epoch: 100,
        })
    );
    assert_eq!(
        registry.complete_slot("rising-tide:nightly-kvm", 100, "aspen2", 2, 15, None, 140),
        Err(DurableScheduleError::SlotAlreadyCompleted {
            schedule_id: "rising-tide:nightly-kvm".into(),
            slot_epoch: 100,
        })
    );
}

#[test]
fn durable_schedule_catch_up_policies_and_calendar_slots_are_deterministic() {
    let mut registry = DurableScheduleRegistry::new();

    // Interval every 60 ticks starting at 60: SkipMissed vs RunLatestOnce.
    registry
        .register(
            DurableScheduleV1::new_interval("interval-skip", "job-a", 60, 60, 20, CatchUpPolicy::SkipMissed)
                .expect("skip schedule"),
        )
        .expect("register skip");
    registry
        .register(
            DurableScheduleV1::new_interval("interval-latest", "job-b", 60, 60, 20, CatchUpPolicy::RunLatestOnce)
                .expect("latest schedule"),
        )
        .expect("register latest");

    // Calendar slot: daily at 03:00 and 15:00 (slot_width = 3600, cycle = 24, active = {3, 15}).
    let mut daily_slots = BTreeSet::new();
    daily_slots.insert(3);
    daily_slots.insert(15);
    registry
        .register(
            DurableScheduleV1::new_calendar_slot(
                "daily-backup",
                "onix-backup",
                3600,
                24,
                daily_slots,
                0,
                0,
                600,
                CatchUpPolicy::RunLatestOnce,
            )
            .expect("calendar schedule"),
        )
        .expect("register calendar");

    // Cluster returns from outage at tick 250 (interval slots 60, 120, 180, 240 elapsed; next is 300).
    let tick_250 = registry.tick(250).expect("tick 250");

    // SkipMissed dropped all 4 strictly past slots (60, 120, 180, 240) and advanced next_due to 300.
    assert_eq!(tick_250.skipped_missed.get("interval-skip"), Some(&4));
    assert_eq!(registry.schedule("interval-skip").expect("skip").next_due_tick, 300);

    // RunLatestOnce collapsed 3 older slots (60, 120, 180) and emitted ONLY latest slot 240 once.
    assert_eq!(tick_250.skipped_missed.get("interval-latest"), Some(&3));
    assert_eq!(tick_250.due_slots.len(), 1);
    assert_eq!(tick_250.due_slots[0].schedule_id, "interval-latest");
    assert_eq!(tick_250.due_slots[0].slot_epoch, 240);
    assert_eq!(tick_250.due_slots[0].missed_slots_collapsed, 3);

    // At tick 300 exact, SkipMissed fires on-time slot 300!
    let tick_300 = registry.tick(300).expect("tick 300");
    assert!(tick_300.due_slots.iter().any(|slot| slot.schedule_id == "interval-skip" && slot.slot_epoch == 300));

    // Advance to day 2 at 16:00 UTC (tick = 24*3600 + 16*3600 = 144_000).
    // Calendar slots missed: day0@03:00 (10_800), day0@15:00 (54_000), day1@03:00 (97_200),
    // day1@15:00 (140_400) -> RunLatestOnce collapses 3 and emits ONLY 140_400!
    let tick_calendar = registry.tick(144_000).expect("tick day 2 16:00");
    let cal_due = tick_calendar
        .due_slots
        .iter()
        .find(|slot| slot.schedule_id == "daily-backup")
        .expect("calendar due slot");
    assert_eq!(cal_due.slot_epoch, 140_400);
    assert_eq!(cal_due.missed_slots_collapsed, 3);

    // Tick regression is rejected.
    assert!(matches!(registry.tick(100), Err(DurableScheduleError::TickRegression { .. })));
}
