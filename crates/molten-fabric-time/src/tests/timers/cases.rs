//! Boundary-safety, delayed-completion, and catch-up tests for `DurableScheduleLedger`.

use super::super::*;

#[test]
fn durable_schedule_catch_up_policies_and_calendar_slots_are_deterministic() {
    let mut registry = DurableScheduleLedger::new();
    super::register_interval(&mut registry, super::IntervalFixture {
        schedule_id: "interval-skip",
        target_job: "job-a",
        catch_up: CatchUpPolicy::SkipMissed,
    });
    super::register_interval(&mut registry, super::IntervalFixture {
        schedule_id: "interval-latest",
        target_job: "job-b",
        catch_up: CatchUpPolicy::RunLatestOnce,
    });

    let mut daily_slots = std::collections::BTreeSet::new();
    daily_slots.insert(3);
    daily_slots.insert(15);
    registry
        .register(
            DurableScheduleV1::new_calendar_slot(CalendarSlotSpec {
                schedule_id: "daily-backup".to_owned(),
                target_job: "onix-backup".to_owned(),
                slot_width_ticks: 3600,
                cycle_slots: 24,
                active_slots: daily_slots,
                epoch_anchor_ticks: 0,
                start_tick: 0,
                lease_ttl_ticks: 600,
                catch_up: CatchUpPolicy::RunLatestOnce,
            })
            .expect("calendar schedule"),
        )
        .expect("register calendar");

    let tick_250 = registry.tick(250).expect("tick 250");
    assert_eq!(tick_250.skipped_missed.get("interval-skip"), Some(&4));
    assert_eq!(registry.schedule("interval-skip").expect("skip").next_due_tick, 300);

    assert_eq!(tick_250.skipped_missed.get("interval-latest"), Some(&3));
    assert_eq!(tick_250.due_slots.len(), 1);
    assert_eq!(tick_250.due_slots[0].schedule_id, "interval-latest");
    assert_eq!(tick_250.due_slots[0].slot_epoch, 240);
    assert_eq!(tick_250.due_slots[0].missed_slots_collapsed, 3);

    let tick_300 = registry.tick(300).expect("tick 300");
    assert!(tick_300.due_slots.iter().any(|slot| slot.schedule_id == "interval-skip" && slot.slot_epoch == 300));

    let tick_calendar = registry.tick(144_000).expect("tick day 2 16:00");
    let cal_due = tick_calendar
        .due_slots
        .iter()
        .find(|slot| slot.schedule_id == "daily-backup")
        .expect("calendar due slot");
    assert_eq!(cal_due.slot_epoch, 140_400);
    assert_eq!(cal_due.missed_slots_collapsed, 3);
    assert!(matches!(registry.tick(100), Err(DurableScheduleError::TickRegression { .. })));
}

fn verify_delayed_completion_and_idempotent_ticks(registry: &mut DurableScheduleLedger) {
    assert!(registry.tick(50).expect("tick 50").due_slots.is_empty());

    registry
        .claim_slot(SlotLeaseRequest {
            schedule_id: "delayed-latest",
            slot_epoch: 100,
            holder_node: "aspen1",
            fence_term: 1,
            fence_index: 1,
            now_tick: 100,
        })
        .expect("claim 100");
    registry
        .complete_slot(
            SlotLeaseRequest {
                schedule_id: "delayed-latest",
                slot_epoch: 100,
                holder_node: "aspen1",
                fence_term: 1,
                fence_index: 1,
                now_tick: 180,
            },
            None,
        )
        .expect("delayed complete at 180");

    assert_eq!(registry.schedule("delayed-latest").expect("sched").next_due_tick, 160);
    let catchup = registry.tick(180).expect("tick 180");
    assert_eq!(catchup.due_slots.len(), 1);
    assert_eq!(catchup.due_slots[0].slot_epoch, 160);

    let jump = registry.tick(340).expect("tick 340");
    assert_eq!(jump.skipped_missed.get("delayed-latest"), Some(&3));
    assert_eq!(jump.due_slots[0].slot_epoch, 340);
    let repeated = registry.tick(340).expect("repeated tick 340");
    assert_eq!(repeated.skipped_missed.get("delayed-latest"), None);
    assert_eq!(repeated.due_slots[0].slot_epoch, 340);
    assert_eq!(repeated.due_slots[0].missed_slots_collapsed, 0);
}

fn verify_off_cadence_and_u64_max_rejections(registry: &mut DurableScheduleLedger) {
    assert!(matches!(
        registry.claim_slot(SlotLeaseRequest {
            schedule_id: "delayed-latest",
            slot_epoch: 341,
            holder_node: "aspen1",
            fence_term: 2,
            fence_index: 1,
            now_tick: 345,
        }),
        Err(DurableScheduleError::InvalidSchedule(_))
    ));
    assert!(matches!(
        registry.claim_slot(SlotLeaseRequest {
            schedule_id: "delayed-latest",
            slot_epoch: 220,
            holder_node: "aspen1",
            fence_term: 2,
            fence_index: 1,
            now_tick: 345,
        }),
        Err(DurableScheduleError::SlotNotDue { .. })
    ));
    assert!(matches!(
        registry.claim_slot(SlotLeaseRequest {
            schedule_id: "delayed-latest",
            slot_epoch: 340,
            holder_node: "aspen1",
            fence_term: 2,
            fence_index: 1,
            now_tick: u64::MAX,
        }),
        Err(DurableScheduleError::InvalidSchedule(_))
    ));
    assert!(matches!(
        registry.complete_slot(
            SlotLeaseRequest {
                schedule_id: "delayed-latest",
                slot_epoch: 340,
                holder_node: "aspen1",
                fence_term: 2,
                fence_index: 1,
                now_tick: u64::MAX,
            },
            None,
        ),
        Err(DurableScheduleError::NoActiveClaim { .. })
    ));
    assert_eq!(registry.logical_tick(), 340);
}

#[test]
fn durable_schedule_boundary_safety_delayed_completion_and_tick_idempotency() {
    let cadence = ScheduleCadence::Interval {
        every_ticks: 1,
        anchor_tick: 0,
    };
    assert_eq!(cadence.count_slots_in_range(0..=u64::MAX), u64::MAX);
    assert!(matches!(
        DurableScheduleV1::new_interval(IntervalSpec {
            schedule_id: "bad-zero".to_owned(),
            target_job: "job".to_owned(),
            every_ticks: 0,
            first_due_tick: 100,
            lease_ttl_ticks: 10,
            catch_up: CatchUpPolicy::SkipMissed,
        }),
        Err(DurableScheduleError::InvalidSchedule(_))
    ));

    let mut registry = DurableScheduleLedger::new();
    registry
        .register(
            DurableScheduleV1::new_interval(IntervalSpec {
                schedule_id: "delayed-latest".to_owned(),
                target_job: "job-x".to_owned(),
                every_ticks: 60,
                first_due_tick: 100,
                lease_ttl_ticks: 100,
                catch_up: CatchUpPolicy::RunLatestOnce,
            })
            .expect("valid schedule"),
        )
        .expect("register");

    verify_delayed_completion_and_idempotent_ticks(&mut registry);
    verify_off_cadence_and_u64_max_rejections(&mut registry);
}
