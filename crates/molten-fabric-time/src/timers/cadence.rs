/// Periodic cadence evaluated purely in logical fabric ticks.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ScheduleCadence {
    /// Fires at `anchor_tick + k * every_ticks` for `k = 0, 1, 2, ...`.
    Interval { every_ticks: u64, anchor_tick: u64 },
    /// Fires on specific `active_slots` within a repeating cycle of `cycle_length_slots` slots,
    /// each of width `slot_width_ticks`, anchored at `epoch_offset_ticks`.
    ///
    /// Example (daily at 03:00 UTC with 1 tick = 1 second):
    /// `slot_width_ticks = 3600`, `cycle_length_slots = 24`, `active_slots = {3}`,
    /// `epoch_offset_ticks = 0`.
    CalendarSlot {
        slot_width_ticks: u64,
        cycle_length_slots: u64,
        active_slots: std::collections::BTreeSet<u64>,
        epoch_offset_ticks: u64,
    },
}

impl ScheduleCadence {
    pub fn validate(&self) -> Result<(), super::DurableScheduleError> {
        match self {
            Self::Interval { every_ticks, .. } => {
                if *every_ticks == 0 {
                    return Err(super::DurableScheduleError::InvalidSchedule(
                        "interval every_ticks must be greater than zero".into(),
                    ));
                }
                Ok(())
            }
            Self::CalendarSlot {
                slot_width_ticks,
                cycle_length_slots,
                active_slots,
                ..
            } => {
                if *slot_width_ticks == 0 {
                    return Err(super::DurableScheduleError::InvalidSchedule(
                        "calendar slot_width_ticks must be greater than zero".into(),
                    ));
                }
                if *cycle_length_slots == 0 {
                    return Err(super::DurableScheduleError::InvalidSchedule(
                        "calendar cycle_length_slots must be greater than zero".into(),
                    ));
                }
                if active_slots.is_empty() {
                    return Err(super::DurableScheduleError::InvalidSchedule(
                        "calendar active_slots must not be empty".into(),
                    ));
                }
                if let Some(&bad) = active_slots.iter().find(|&&slot| slot >= *cycle_length_slots) {
                    return Err(super::DurableScheduleError::InvalidSchedule(format!(
                        "calendar active slot {bad} must be strictly less than cycle_length_slots {cycle_length_slots}"
                    )));
                }
                Ok(())
            }
        }
    }

    /// First scheduled slot tick `>= from_tick`.
    pub fn first_slot_at_or_after(&self, from_tick: u64) -> Option<u64> {
        match *self {
            Self::Interval {
                every_ticks,
                anchor_tick,
            } => {
                if every_ticks == 0 {
                    return None;
                }
                if from_tick <= anchor_tick {
                    return Some(anchor_tick);
                }
                let delta = from_tick.saturating_sub(anchor_tick);
                let steps = delta.div_ceil(every_ticks);
                anchor_tick.checked_add(steps.checked_mul(every_ticks)?)
            }
            Self::CalendarSlot {
                slot_width_ticks,
                cycle_length_slots,
                ref active_slots,
                epoch_offset_ticks,
            } => {
                if slot_width_ticks == 0 || cycle_length_slots == 0 || active_slots.is_empty() {
                    return None;
                }
                let global_slot = if from_tick <= epoch_offset_ticks {
                    0
                } else {
                    from_tick.saturating_sub(epoch_offset_ticks).div_ceil(slot_width_ticks)
                };
                let cycle = global_slot.checked_div(cycle_length_slots)?;
                let phase = global_slot.checked_rem(cycle_length_slots)?;
                let next_global = if let Some(&slot) = active_slots.range(phase..).next() {
                    cycle.checked_mul(cycle_length_slots)?.checked_add(slot)?
                } else {
                    let first = *active_slots.iter().next()?;
                    cycle.checked_add(1)?.checked_mul(cycle_length_slots)?.checked_add(first)?
                };
                epoch_offset_ticks.checked_add(next_global.checked_mul(slot_width_ticks)?)
            }
        }
    }

    /// Latest scheduled slot tick `<= at_tick`, if any slot exists at or before `at_tick`.
    pub fn latest_slot_at_or_before(&self, at_tick: u64) -> Option<u64> {
        match *self {
            Self::Interval {
                every_ticks,
                anchor_tick,
            } => {
                if every_ticks == 0 || at_tick < anchor_tick {
                    return None;
                }
                let steps = at_tick.saturating_sub(anchor_tick).checked_div(every_ticks)?;
                anchor_tick.checked_add(steps.checked_mul(every_ticks)?)
            }
            Self::CalendarSlot {
                slot_width_ticks,
                cycle_length_slots,
                ref active_slots,
                epoch_offset_ticks,
            } => {
                if slot_width_ticks == 0 || cycle_length_slots == 0 || active_slots.is_empty() {
                    return None;
                }
                if at_tick < epoch_offset_ticks {
                    return None;
                }
                let global_slot = at_tick.saturating_sub(epoch_offset_ticks).checked_div(slot_width_ticks)?;
                let cycle = global_slot.checked_div(cycle_length_slots)?;
                let phase = global_slot.checked_rem(cycle_length_slots)?;
                let prev_global = if let Some(&slot) = active_slots.range(..=phase).next_back() {
                    cycle.checked_mul(cycle_length_slots)?.checked_add(slot)?
                } else if cycle > 0 {
                    let last = *active_slots.iter().next_back()?;
                    cycle.saturating_sub(1).checked_mul(cycle_length_slots)?.checked_add(last)?
                } else {
                    return None;
                };
                epoch_offset_ticks.checked_add(prev_global.checked_mul(slot_width_ticks)?)
            }
        }
    }

    /// First scheduled slot strictly after `after_tick`.
    pub fn next_slot_after(&self, after_tick: u64) -> Option<u64> {
        self.first_slot_at_or_after(after_tick.checked_add(1)?)
    }

    /// Exact number of scheduled slots in the inclusive window `[start_tick, end_tick]`.
    pub fn count_slots_in_range(&self, start_tick: u64, end_tick: u64) -> u64 {
        if start_tick > end_tick {
            return 0;
        }
        let Some(first) = self.first_slot_at_or_after(start_tick) else {
            return 0;
        };
        let Some(last) = self.latest_slot_at_or_before(end_tick) else {
            return 0;
        };
        if first > last {
            return 0;
        }
        match *self {
            Self::Interval { every_ticks, .. } => {
                let Some(steps) = last.saturating_sub(first).checked_div(every_ticks) else {
                    return 0;
                };
                steps.saturating_add(1)
            }
            Self::CalendarSlot {
                slot_width_ticks,
                cycle_length_slots,
                ref active_slots,
                epoch_offset_ticks,
            } => {
                let (Some(first_global), Some(last_global)) = (
                    first.saturating_sub(epoch_offset_ticks).checked_div(slot_width_ticks),
                    last.saturating_sub(epoch_offset_ticks).checked_div(slot_width_ticks),
                ) else {
                    return 0;
                };
                let (Some(first_cycle), Some(first_phase), Some(last_cycle), Some(last_phase)) = (
                    first_global.checked_div(cycle_length_slots),
                    first_global.checked_rem(cycle_length_slots),
                    last_global.checked_div(cycle_length_slots),
                    last_global.checked_rem(cycle_length_slots),
                ) else {
                    return 0;
                };
                if first_cycle == last_cycle {
                    count_u64(active_slots.range(first_phase..=last_phase))
                } else {
                    let active_per_cycle = count_u64(active_slots.iter());
                    let head = count_u64(active_slots.range(first_phase..));
                    let tail = count_u64(active_slots.range(..=last_phase));
                    let full_cycles = last_cycle.saturating_sub(first_cycle).saturating_sub(1);
                    head.saturating_add(tail).saturating_add(full_cycles.saturating_mul(active_per_cycle))
                }
            }
        }
    }
}

fn count_u64<I>(iter: I) -> u64
where I: Iterator {
    iter.fold(0_u64, |acc, _| acc.saturating_add(1))
}

/// Deterministic behavior when one or more scheduled slots elapsed before `now_tick`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum CatchUpPolicy {
    /// Drop all strictly past missed slots (`slot_epoch < now_tick`) and advance `next_due_tick`
    /// to the next upcoming slot; fires only when evaluated on an exact due slot (`slot ==
    /// now_tick`).
    SkipMissed,
    /// Collapse any backlog of missed slots (`next_due_tick..=now_tick`) into a single due
    /// execution of the latest missed slot, advancing `next_due_tick` to the next future slot.
    RunLatestOnce,
}

impl CatchUpPolicy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SkipMissed => "skip-missed",
            Self::RunLatestOnce => "run-latest-once",
        }
    }
}
