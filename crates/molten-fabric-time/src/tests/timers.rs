//! Positive and negative tests for `DurableScheduleLedger` (`DurableScheduleV1`,
//! `ScheduleTriggerClaim`, `ScheduleTickOutcome`, monotonic lease fencing, at-most-once execution,
//! failover takeover, and `SkipMissed` vs `RunLatestOnce` catch-up policies).

mod cases;

use super::*;

pub(super) struct IntervalFixture<'a> {
    pub(super) schedule_id: &'a str,
    pub(super) target_job: &'a str,
    pub(super) catch_up: CatchUpPolicy,
}

pub(super) fn register_interval(registry: &mut DurableScheduleLedger, fixture: IntervalFixture<'_>) {
    registry
        .register(
            DurableScheduleV1::new_interval(IntervalSpec {
                schedule_id: fixture.schedule_id.to_owned(),
                target_job: fixture.target_job.to_owned(),
                every_ticks: 60,
                first_due_tick: 60,
                lease_ttl_ticks: 20,
                catch_up: fixture.catch_up,
            })
            .expect("valid interval schedule"),
        )
        .expect("register interval schedule");
}

fn verify_initial_claim_and_race(registry: &mut DurableScheduleLedger) {
    let before = registry.tick(99).expect("tick 99");
    assert!(before.due_slots.is_empty());

    let due = registry.tick(100).expect("tick 100");
    assert_eq!(due.due_slots.len(), 1);
    assert_eq!(due.due_slots[0].slot_epoch, 100);
    assert!(!due.due_slots[0].is_takeover);

    let claim1 = registry
        .claim_slot(SlotLeaseRequest {
            schedule_id: "rising-tide:nightly-kvm",
            slot_epoch: 100,
            holder_node: "aspen1",
            fence_term: 1,
            fence_index: 10,
            now_tick: 100,
        })
        .expect("aspen1 claims slot 100");
    assert_eq!(claim1.lease_until_tick, 130);
    assert_eq!(claim1.attempt, 1);

    assert_eq!(
        registry.claim_slot(SlotLeaseRequest {
            schedule_id: "rising-tide:nightly-kvm",
            slot_epoch: 100,
            holder_node: "aspen2",
            fence_term: 1,
            fence_index: 11,
            now_tick: 110,
        }),
        Err(DurableScheduleError::AlreadyClaimed {
            schedule_id: "rising-tide:nightly-kvm".into(),
            slot_epoch: 100,
            holder_node: "aspen1".into(),
            lease_until_tick: 130,
        })
    );
}

fn verify_failover_takeover_and_stale_fence(registry: &mut DurableScheduleLedger) {
    let failover = registry.tick(130).expect("tick 130 expires lease");
    assert_eq!(failover.expired_claims.len(), 1);
    assert_eq!(failover.expired_claims[0].holder_node, "aspen1");
    assert_eq!(failover.due_slots.len(), 1);
    assert_eq!(failover.due_slots[0].slot_epoch, 100);
    assert!(failover.due_slots[0].is_takeover);

    assert!(matches!(
        registry.claim_slot(SlotLeaseRequest {
            schedule_id: "rising-tide:nightly-kvm",
            slot_epoch: 100,
            holder_node: "aspen1",
            fence_term: 1,
            fence_index: 10,
            now_tick: 131,
        }),
        Err(DurableScheduleError::StaleFenceToken { .. })
    ));

    let claim2 = registry
        .claim_slot(SlotLeaseRequest {
            schedule_id: "rising-tide:nightly-kvm",
            slot_epoch: 100,
            holder_node: "aspen2",
            fence_term: 2,
            fence_index: 15,
            now_tick: 131,
        })
        .expect("aspen2 takes over slot 100");
    assert_eq!(claim2.attempt, 2);
    assert_eq!(claim2.lease_until_tick, 161);

    assert_eq!(
        registry.complete_slot(
            SlotLeaseRequest {
                schedule_id: "rising-tide:nightly-kvm",
                slot_epoch: 100,
                holder_node: "aspen1",
                fence_term: 1,
                fence_index: 10,
                now_tick: 135,
            },
            Some("blake3:stale".into()),
        ),
        Err(DurableScheduleError::StaleFenceToken {
            schedule_id: "rising-tide:nightly-kvm".into(),
            required: (2, 15),
            presented: (1, 10),
        })
    );
}

fn verify_completion_and_at_most_once(registry: &mut DurableScheduleLedger) {
    let receipt = registry
        .complete_slot(
            SlotLeaseRequest {
                schedule_id: "rising-tide:nightly-kvm",
                slot_epoch: 100,
                holder_node: "aspen2",
                fence_term: 2,
                fence_index: 15,
                now_tick: 136,
            },
            Some("blake3:valid-receipt".into()),
        )
        .expect("aspen2 completes slot 100");
    assert_eq!(receipt.completed_by_node, "aspen2");
    assert!(registry.is_slot_completed("rising-tide:nightly-kvm", 100));

    assert_eq!(
        registry.claim_slot(SlotLeaseRequest {
            schedule_id: "rising-tide:nightly-kvm",
            slot_epoch: 100,
            holder_node: "aspen3",
            fence_term: 3,
            fence_index: 20,
            now_tick: 140,
        }),
        Err(DurableScheduleError::SlotAlreadyCompleted {
            schedule_id: "rising-tide:nightly-kvm".into(),
            slot_epoch: 100,
        })
    );
    assert_eq!(
        registry.complete_slot(
            SlotLeaseRequest {
                schedule_id: "rising-tide:nightly-kvm",
                slot_epoch: 100,
                holder_node: "aspen2",
                fence_term: 2,
                fence_index: 15,
                now_tick: 140,
            },
            None,
        ),
        Err(DurableScheduleError::SlotAlreadyCompleted {
            schedule_id: "rising-tide:nightly-kvm".into(),
            slot_epoch: 100,
        })
    );
}

#[test]
fn durable_schedule_fires_slot_at_most_once_under_concurrent_claim_race_and_leader_failover() {
    let mut registry = DurableScheduleLedger::new();
    let schedule = DurableScheduleV1::new_interval(IntervalSpec {
        schedule_id: "rising-tide:nightly-kvm".to_owned(),
        target_job: "aspen-verify-kvm".to_owned(),
        every_ticks: 60,
        first_due_tick: 100,
        lease_ttl_ticks: 30,
        catch_up: CatchUpPolicy::RunLatestOnce,
    })
    .expect("valid interval schedule");
    registry.register(schedule).expect("register schedule");

    verify_initial_claim_and_race(&mut registry);
    verify_failover_takeover_and_stale_fence(&mut registry);
    verify_completion_and_at_most_once(&mut registry);
}
