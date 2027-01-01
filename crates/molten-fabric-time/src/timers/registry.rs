/// Pure, deterministic consensus-backed schedule registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DurableScheduleRegistry {
    pub(super) logical_tick: u64,
    pub(super) schedules: std::collections::BTreeMap<String, super::DurableScheduleV1>,
    pub(super) completed_slots: std::collections::BTreeMap<(String, u64), super::CompletedSlotReceipt>,
}

impl DurableScheduleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    pub fn schedule(&self, schedule_id: &str) -> Option<&super::DurableScheduleV1> {
        self.schedules.get(schedule_id)
    }

    pub fn schedules(&self) -> &std::collections::BTreeMap<String, super::DurableScheduleV1> {
        &self.schedules
    }

    pub fn is_slot_completed(&self, schedule_id: &str, slot_epoch: u64) -> bool {
        self.completed_slots.contains_key(&(schedule_id.to_owned(), slot_epoch))
    }

    pub fn completion_receipt(&self, schedule_id: &str, slot_epoch: u64) -> Option<&super::CompletedSlotReceipt> {
        self.completed_slots.get(&(schedule_id.to_owned(), slot_epoch))
    }

    /// Register a new validated [`DurableScheduleV1`].
    pub fn register(&mut self, schedule: super::DurableScheduleV1) -> Result<(), super::DurableScheduleError> {
        schedule.validate()?;
        if self.schedules.contains_key(&schedule.schedule_id) {
            return Err(super::DurableScheduleError::DuplicateSchedule(schedule.schedule_id));
        }
        if self.schedules.len() >= super::MAX_DURABLE_SCHEDULES {
            return Err(super::DurableScheduleError::CapacityExceeded(super::MAX_DURABLE_SCHEDULES));
        }
        self.schedules.insert(schedule.schedule_id.clone(), schedule);
        Ok(())
    }

    /// Advance logical fabric time to `now_tick`, expire elapsed trigger leases for automatic
    /// takeover, apply deterministic catch-up policies, and emit all due slots in sorted order.
    pub fn tick(&mut self, now_tick: u64) -> Result<super::ScheduleTickOutcome, super::DurableScheduleError> {
        self.advance_tick(now_tick)?;

        let bound = self.schedules.len().min(super::MAX_DURABLE_SCHEDULES);
        let mut outcome = super::ScheduleTickOutcome {
            now_tick,
            expired_claims: Vec::with_capacity(bound),
            skipped_missed: std::collections::BTreeMap::new(),
            due_slots: Vec::with_capacity(bound),
        };

        for schedule in self.schedules.values_mut() {
            if !schedule.enabled {
                continue;
            }
            if !reap_or_keep_active_claim(schedule, now_tick, &mut outcome.expired_claims)? {
                continue;
            }
            if emit_pending_takeover(schedule, &self.completed_slots, &mut outcome.due_slots)? {
                continue;
            }
            evaluate_schedule_cadence(schedule, now_tick, &self.completed_slots, &mut outcome)?;
        }

        Ok(outcome)
    }

    pub(super) fn check_tick_monotonic(&self, now_tick: u64) -> Result<(), super::DurableScheduleError> {
        if now_tick < self.logical_tick {
            return Err(super::DurableScheduleError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        Ok(())
    }

    fn advance_tick(&mut self, now_tick: u64) -> Result<(), super::DurableScheduleError> {
        self.check_tick_monotonic(now_tick)?;
        self.logical_tick = now_tick;
        Ok(())
    }
}

/// Returns `true` when the schedule has no active unexpired claim and may be evaluated further.
fn reap_or_keep_active_claim(
    schedule: &mut super::DurableScheduleV1,
    now_tick: u64,
    expired_claims: &mut Vec<super::ScheduleTriggerClaim>,
) -> Result<bool, super::DurableScheduleError> {
    let Some(claim) = schedule.active_claim.as_ref() else {
        return Ok(true);
    };
    if claim.lease_until_tick > now_tick {
        return Ok(false);
    }
    if let Some(expired) = schedule.active_claim.take() {
        if expired_claims.len() >= super::MAX_DURABLE_SCHEDULES {
            return Err(super::DurableScheduleError::CapacityExceeded(super::MAX_DURABLE_SCHEDULES));
        }
        schedule.pending_takeover_slot = Some(expired.slot_epoch);
        expired_claims.push(expired);
    }
    Ok(true)
}

/// Emits a takeover due slot if an expired slot has not yet completed; returns `true` if emitted.
fn emit_pending_takeover(
    schedule: &mut super::DurableScheduleV1,
    completed_slots: &std::collections::BTreeMap<(String, u64), super::CompletedSlotReceipt>,
    due_slots: &mut Vec<super::DueScheduleSlot>,
) -> Result<bool, super::DurableScheduleError> {
    let Some(takeover_slot) = schedule.pending_takeover_slot else {
        return Ok(false);
    };
    let key = (schedule.schedule_id.clone(), takeover_slot);
    if completed_slots.contains_key(&key) {
        schedule.pending_takeover_slot = None;
        return Ok(false);
    }
    push_due_slot(due_slots, super::DueScheduleSlot {
        schedule_id: schedule.schedule_id.clone(),
        target_job: schedule.target_job.clone(),
        slot_epoch: takeover_slot,
        is_takeover: true,
        missed_slots_collapsed: 0,
    })?;
    Ok(true)
}

fn evaluate_schedule_cadence(
    schedule: &mut super::DurableScheduleV1,
    now_tick: u64,
    completed_slots: &std::collections::BTreeMap<(String, u64), super::CompletedSlotReceipt>,
    outcome: &mut super::ScheduleTickOutcome,
) -> Result<(), super::DurableScheduleError> {
    if now_tick < schedule.next_due_tick {
        return Ok(());
    }
    let Some(latest_due) = schedule.cadence.latest_slot_at_or_before(now_tick) else {
        return Ok(());
    };
    if latest_due < schedule.next_due_tick {
        return Ok(());
    }
    let total_in_window = schedule.cadence.count_slots_in_range(schedule.next_due_tick, latest_due);
    let next_future = schedule.cadence.next_slot_after(now_tick).unwrap_or_else(|| now_tick.saturating_add(1));

    if schedule.catch_up == super::CatchUpPolicy::SkipMissed && latest_due != now_tick {
        record_skipped_missed(&mut outcome.skipped_missed, &schedule.schedule_id, total_in_window)?;
        schedule.next_due_tick = next_future;
        return Ok(());
    }

    let collapsed = total_in_window.saturating_sub(1);
    record_skipped_missed(&mut outcome.skipped_missed, &schedule.schedule_id, collapsed)?;
    if completed_slots.contains_key(&(schedule.schedule_id.clone(), latest_due)) {
        schedule.next_due_tick = next_future;
        return Ok(());
    }
    schedule.next_due_tick = latest_due;
    push_due_slot(&mut outcome.due_slots, super::DueScheduleSlot {
        schedule_id: schedule.schedule_id.clone(),
        target_job: schedule.target_job.clone(),
        slot_epoch: latest_due,
        is_takeover: false,
        missed_slots_collapsed: collapsed,
    })
}

fn record_skipped_missed(
    skipped_missed: &mut std::collections::BTreeMap<String, u64>,
    schedule_id: &str,
    count: u64,
) -> Result<(), super::DurableScheduleError> {
    if count == 0 {
        return Ok(());
    }
    if skipped_missed.len() >= super::MAX_DURABLE_SCHEDULES {
        return Err(super::DurableScheduleError::CapacityExceeded(super::MAX_DURABLE_SCHEDULES));
    }
    skipped_missed.insert(schedule_id.to_owned(), count);
    Ok(())
}

fn push_due_slot(
    due_slots: &mut Vec<super::DueScheduleSlot>,
    slot: super::DueScheduleSlot,
) -> Result<(), super::DurableScheduleError> {
    if due_slots.len() >= super::MAX_DURABLE_SCHEDULES {
        return Err(super::DurableScheduleError::CapacityExceeded(super::MAX_DURABLE_SCHEDULES));
    }
    due_slots.push(slot);
    Ok(())
}
