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
        let mut expired_claims = Vec::with_capacity(bound);
        let mut skipped_missed = std::collections::BTreeMap::new();
        let mut due_slots = Vec::with_capacity(bound);

        for schedule in self.schedules.values_mut() {
            if !schedule.enabled {
                continue;
            }

            // 1. Check active claim for lease expiry.
            if let Some(claim) = schedule.active_claim.as_ref() {
                if claim.lease_until_tick <= now_tick {
                    if let Some(expired) = schedule.active_claim.take() {
                        if expired_claims.len() >= super::MAX_DURABLE_SCHEDULES {
                            return Err(super::DurableScheduleError::CapacityExceeded(super::MAX_DURABLE_SCHEDULES));
                        }
                        schedule.pending_takeover_slot = Some(expired.slot_epoch);
                        expired_claims.push(expired);
                    }
                } else {
                    // Active unexpired claim owns the current execution window.
                    continue;
                }
            }

            // 2. If a prior claim expired and that slot has not completed, emit automatic takeover.
            if let Some(takeover_slot) = schedule.pending_takeover_slot {
                let key = (schedule.schedule_id.clone(), takeover_slot);
                if !self.completed_slots.contains_key(&key) {
                    if due_slots.len() >= super::MAX_DURABLE_SCHEDULES {
                        return Err(super::DurableScheduleError::CapacityExceeded(super::MAX_DURABLE_SCHEDULES));
                    }
                    due_slots.push(super::DueScheduleSlot {
                        schedule_id: schedule.schedule_id.clone(),
                        target_job: schedule.target_job.clone(),
                        slot_epoch: takeover_slot,
                        is_takeover: true,
                        missed_slots_collapsed: 0,
                    });
                    continue;
                }
                schedule.pending_takeover_slot = None;
            }

            // 3. Evaluate cadence against next_due_tick and CatchUpPolicy.
            if now_tick < schedule.next_due_tick {
                continue;
            }
            let Some(latest_due) = schedule.cadence.latest_slot_at_or_before(now_tick) else {
                continue;
            };
            if latest_due < schedule.next_due_tick {
                continue;
            }
            let total_in_window = schedule.cadence.count_slots_in_range(schedule.next_due_tick, latest_due);
            let next_future = schedule.cadence.next_slot_after(now_tick).unwrap_or_else(|| now_tick.saturating_add(1));

            match schedule.catch_up {
                super::CatchUpPolicy::SkipMissed => {
                    if latest_due == now_tick {
                        let skipped = total_in_window.saturating_sub(1);
                        if skipped > 0 {
                            if skipped_missed.len() >= super::MAX_DURABLE_SCHEDULES {
                                return Err(super::DurableScheduleError::CapacityExceeded(
                                    super::MAX_DURABLE_SCHEDULES,
                                ));
                            }
                            skipped_missed.insert(schedule.schedule_id.clone(), skipped);
                        }
                        if self.completed_slots.contains_key(&(schedule.schedule_id.clone(), latest_due)) {
                            schedule.next_due_tick = next_future;
                        } else {
                            if due_slots.len() >= super::MAX_DURABLE_SCHEDULES {
                                return Err(super::DurableScheduleError::CapacityExceeded(
                                    super::MAX_DURABLE_SCHEDULES,
                                ));
                            }
                            schedule.next_due_tick = latest_due;
                            due_slots.push(super::DueScheduleSlot {
                                schedule_id: schedule.schedule_id.clone(),
                                target_job: schedule.target_job.clone(),
                                slot_epoch: latest_due,
                                is_takeover: false,
                                missed_slots_collapsed: skipped,
                            });
                        }
                    } else {
                        // All slots in [next_due_tick, latest_due] are strictly in the past.
                        if total_in_window > 0 {
                            if skipped_missed.len() >= super::MAX_DURABLE_SCHEDULES {
                                return Err(super::DurableScheduleError::CapacityExceeded(
                                    super::MAX_DURABLE_SCHEDULES,
                                ));
                            }
                            skipped_missed.insert(schedule.schedule_id.clone(), total_in_window);
                        }
                        schedule.next_due_tick = next_future;
                    }
                }
                super::CatchUpPolicy::RunLatestOnce => {
                    let collapsed = total_in_window.saturating_sub(1);
                    if collapsed > 0 {
                        if skipped_missed.len() >= super::MAX_DURABLE_SCHEDULES {
                            return Err(super::DurableScheduleError::CapacityExceeded(super::MAX_DURABLE_SCHEDULES));
                        }
                        skipped_missed.insert(schedule.schedule_id.clone(), collapsed);
                    }
                    if self.completed_slots.contains_key(&(schedule.schedule_id.clone(), latest_due)) {
                        schedule.next_due_tick = next_future;
                    } else {
                        if due_slots.len() >= super::MAX_DURABLE_SCHEDULES {
                            return Err(super::DurableScheduleError::CapacityExceeded(super::MAX_DURABLE_SCHEDULES));
                        }
                        schedule.next_due_tick = latest_due;
                        due_slots.push(super::DueScheduleSlot {
                            schedule_id: schedule.schedule_id.clone(),
                            target_job: schedule.target_job.clone(),
                            slot_epoch: latest_due,
                            is_takeover: false,
                            missed_slots_collapsed: collapsed,
                        });
                    }
                }
            }
        }

        Ok(super::ScheduleTickOutcome {
            now_tick,
            expired_claims,
            skipped_missed,
            due_slots,
        })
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
