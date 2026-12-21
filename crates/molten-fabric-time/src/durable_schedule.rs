//! Consensus-backed durable timer / cron / trigger scheduler (`DurableScheduleRegistry`).
//!
//! Pure, deterministic state machine designed to replace host-local systemd timers across the
//! fleet and power Aspen Rising-Tide schedules without wall-clock nondeterminism:
//!
//! - Supports both fixed-interval (`ScheduleCadence::Interval`) and periodic calendar-slot
//!   (`ScheduleCadence::CalendarSlot`) schedules in pure integer logical fabric ticks (O(log k)
//!   closed-form evaluation, immune to long-outage loops).
//! - Enforces strictly monotonic Raft lease fencing (`fence_term`, `fence_index`, `holder_node`,
//!   `lease_until_tick`).
//! - Guarantees idempotent at-most-once execution per `(schedule_id, slot_epoch)`.
//! - Supports automatic lease-expiry takeover after leader or worker crash.
//! - Implements deterministic catch-up policies (`CatchUpPolicy::SkipMissed` vs
//!   `CatchUpPolicy::RunLatestOnce`).

use std::collections::BTreeMap;
use std::collections::BTreeSet;

pub const DURABLE_SCHEDULE_SCHEMA: &str = "aspen.durable-schedule.v1";
pub const MAX_DURABLE_SCHEDULES: usize = 2_048;

/// Periodic cadence evaluated purely in logical fabric ticks.
#[derive(Debug, Clone, PartialEq, Eq)]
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
        active_slots: BTreeSet<u64>,
        epoch_offset_ticks: u64,
    },
}

impl ScheduleCadence {
    pub fn validate(&self) -> Result<(), DurableScheduleError> {
        match self {
            Self::Interval { every_ticks, .. } => {
                if *every_ticks == 0 {
                    return Err(DurableScheduleError::InvalidSchedule(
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
                    return Err(DurableScheduleError::InvalidSchedule(
                        "calendar slot_width_ticks must be greater than zero".into(),
                    ));
                }
                if *cycle_length_slots == 0 {
                    return Err(DurableScheduleError::InvalidSchedule(
                        "calendar cycle_length_slots must be greater than zero".into(),
                    ));
                }
                if active_slots.is_empty() {
                    return Err(DurableScheduleError::InvalidSchedule(
                        "calendar active_slots must not be empty".into(),
                    ));
                }
                if let Some(&bad) = active_slots.iter().find(|&&slot| slot >= *cycle_length_slots) {
                    return Err(DurableScheduleError::InvalidSchedule(format!(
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
                let cycle = global_slot / cycle_length_slots;
                let phase = global_slot % cycle_length_slots;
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
                let steps = at_tick.saturating_sub(anchor_tick) / every_ticks;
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
                let global_slot = at_tick.saturating_sub(epoch_offset_ticks) / slot_width_ticks;
                let cycle = global_slot / cycle_length_slots;
                let phase = global_slot % cycle_length_slots;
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
                if every_ticks == 0 {
                    return 0;
                }
                (last.saturating_sub(first) / every_ticks).saturating_add(1)
            }
            Self::CalendarSlot {
                slot_width_ticks,
                cycle_length_slots,
                ref active_slots,
                epoch_offset_ticks,
            } => {
                let first_global = first.saturating_sub(epoch_offset_ticks) / slot_width_ticks;
                let last_global = last.saturating_sub(epoch_offset_ticks) / slot_width_ticks;
                let active_per_cycle = u64::try_from(active_slots.len()).unwrap_or(0);
                let first_cycle = first_global / cycle_length_slots;
                let first_phase = first_global % cycle_length_slots;
                let last_cycle = last_global / cycle_length_slots;
                let last_phase = last_global % cycle_length_slots;
                if first_cycle == last_cycle {
                    u64::try_from(active_slots.range(first_phase..=last_phase).count()).unwrap_or(0)
                } else {
                    let head = u64::try_from(active_slots.range(first_phase..).count()).unwrap_or(0);
                    let tail = u64::try_from(active_slots.range(..=last_phase).count()).unwrap_or(0);
                    let full_cycles = last_cycle.saturating_sub(first_cycle).saturating_sub(1);
                    head.saturating_add(tail).saturating_add(full_cycles.saturating_mul(active_per_cycle))
                }
            }
        }
    }
}

/// Deterministic behavior when one or more scheduled slots elapsed before `now_tick`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

/// Active lease-fenced trigger claim held by a worker/leader for `(schedule_id, slot_epoch)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleTriggerClaim {
    pub schedule_id: String,
    pub slot_epoch: u64,
    pub fence_term: u64,
    pub fence_index: u64,
    pub holder_node: String,
    pub claimed_at_tick: u64,
    pub lease_until_tick: u64,
    pub attempt: u64,
}

/// Immutable receipt proving at-most-once completion of `(schedule_id, slot_epoch)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletedSlotReceipt {
    pub schedule_id: String,
    pub slot_epoch: u64,
    pub fence_term: u64,
    pub fence_index: u64,
    pub completed_by_node: String,
    pub completed_at_tick: u64,
    pub receipt_ref: Option<String>,
}

/// One due slot emitted by [`DurableScheduleRegistry::tick`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueScheduleSlot {
    pub schedule_id: String,
    pub target_job: String,
    pub slot_epoch: u64,
    pub is_takeover: bool,
    pub missed_slots_collapsed: u64,
}

/// Deterministic summary returned by [`DurableScheduleRegistry::tick`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleTickOutcome {
    pub now_tick: u64,
    pub expired_claims: Vec<ScheduleTriggerClaim>,
    pub skipped_missed: BTreeMap<String, u64>,
    pub due_slots: Vec<DueScheduleSlot>,
}

/// Consensus-replicated durable schedule definition (`aspen.durable-schedule.v1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableScheduleV1 {
    pub schema: String,
    pub schedule_id: String,
    pub target_job: String,
    pub cadence: ScheduleCadence,
    pub catch_up: CatchUpPolicy,
    pub lease_ttl_ticks: u64,
    pub enabled: bool,
    pub next_due_tick: u64,
    pub last_completed_slot: Option<u64>,
    pub last_receipt_ref: Option<String>,
    pub active_claim: Option<ScheduleTriggerClaim>,
    pub pending_takeover_slot: Option<u64>,
    pub fence_term: u64,
    pub fence_index: u64,
    pub required_capabilities: BTreeSet<String>,
}

impl DurableScheduleV1 {
    /// Construct a new interval schedule starting at `first_due_tick`.
    pub fn new_interval(
        schedule_id: impl Into<String>,
        target_job: impl Into<String>,
        every_ticks: u64,
        first_due_tick: u64,
        lease_ttl_ticks: u64,
        catch_up: CatchUpPolicy,
    ) -> Result<Self, DurableScheduleError> {
        let schedule = Self {
            schema: DURABLE_SCHEDULE_SCHEMA.to_owned(),
            schedule_id: schedule_id.into(),
            target_job: target_job.into(),
            cadence: ScheduleCadence::Interval {
                every_ticks,
                anchor_tick: first_due_tick,
            },
            catch_up,
            lease_ttl_ticks,
            enabled: true,
            next_due_tick: first_due_tick,
            last_completed_slot: None,
            last_receipt_ref: None,
            active_claim: None,
            pending_takeover_slot: None,
            fence_term: 0,
            fence_index: 0,
            required_capabilities: BTreeSet::new(),
        };
        schedule.validate()?;
        Ok(schedule)
    }

    /// Construct a new calendar-slot schedule aligned to the first slot at or after `start_tick`.
    pub fn new_calendar_slot(
        schedule_id: impl Into<String>,
        target_job: impl Into<String>,
        slot_width_ticks: u64,
        cycle_length_slots: u64,
        active_slots: BTreeSet<u64>,
        epoch_offset_ticks: u64,
        start_tick: u64,
        lease_ttl_ticks: u64,
        catch_up: CatchUpPolicy,
    ) -> Result<Self, DurableScheduleError> {
        let cadence = ScheduleCadence::CalendarSlot {
            slot_width_ticks,
            cycle_length_slots,
            active_slots,
            epoch_offset_ticks,
        };
        cadence.validate()?;
        let next_due_tick = cadence
            .first_slot_at_or_after(start_tick)
            .ok_or_else(|| DurableScheduleError::InvalidSchedule("calendar cadence overflowed tick domain".into()))?;
        let schedule = Self {
            schema: DURABLE_SCHEDULE_SCHEMA.to_owned(),
            schedule_id: schedule_id.into(),
            target_job: target_job.into(),
            cadence,
            catch_up,
            lease_ttl_ticks,
            enabled: true,
            next_due_tick,
            last_completed_slot: None,
            last_receipt_ref: None,
            active_claim: None,
            pending_takeover_slot: None,
            fence_term: 0,
            fence_index: 0,
            required_capabilities: BTreeSet::new(),
        };
        schedule.validate()?;
        Ok(schedule)
    }

    pub fn validate(&self) -> Result<(), DurableScheduleError> {
        if self.schema != DURABLE_SCHEDULE_SCHEMA {
            return Err(DurableScheduleError::InvalidSchedule(format!(
                "invalid schema `{}`, expected `{DURABLE_SCHEDULE_SCHEMA}`",
                self.schema
            )));
        }
        if self.schedule_id.trim().is_empty() {
            return Err(DurableScheduleError::InvalidSchedule("schedule_id must not be empty".into()));
        }
        if self.target_job.trim().is_empty() {
            return Err(DurableScheduleError::InvalidSchedule("target_job must not be empty".into()));
        }
        if self.lease_ttl_ticks == 0 {
            return Err(DurableScheduleError::InvalidSchedule("lease_ttl_ticks must be greater than zero".into()));
        }
        self.cadence.validate()
    }
}

/// Typed errors returned by [`DurableScheduleRegistry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DurableScheduleError {
    InvalidSchedule(String),
    DuplicateSchedule(String),
    ScheduleNotFound(String),
    ScheduleDisabled(String),
    CapacityExceeded(usize),
    TickRegression {
        current_tick: u64,
        presented_tick: u64,
    },
    SlotAlreadyCompleted {
        schedule_id: String,
        slot_epoch: u64,
    },
    SlotNotDue {
        schedule_id: String,
        slot_epoch: u64,
        now_tick: u64,
    },
    AlreadyClaimed {
        schedule_id: String,
        slot_epoch: u64,
        holder_node: String,
        lease_until_tick: u64,
    },
    StaleFenceToken {
        schedule_id: String,
        required: (u64, u64),
        presented: (u64, u64),
    },
    NoActiveClaim {
        schedule_id: String,
        slot_epoch: u64,
    },
    HolderMismatch {
        schedule_id: String,
        expected: String,
        presented: String,
    },
    LeaseExpired {
        schedule_id: String,
        slot_epoch: u64,
        lease_until_tick: u64,
        now_tick: u64,
    },
}

impl std::fmt::Display for DurableScheduleError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSchedule(detail) => write!(formatter, "invalid durable schedule: {detail}"),
            Self::DuplicateSchedule(id) => write!(formatter, "durable schedule `{id}` already exists"),
            Self::ScheduleNotFound(id) => write!(formatter, "durable schedule `{id}` not found"),
            Self::ScheduleDisabled(id) => write!(formatter, "durable schedule `{id}` is disabled"),
            Self::CapacityExceeded(max) => write!(formatter, "durable schedule registry exceeded max capacity {max}"),
            Self::TickRegression {
                current_tick,
                presented_tick,
            } => write!(formatter, "logical tick {presented_tick} regressed below {current_tick}"),
            Self::SlotAlreadyCompleted {
                schedule_id,
                slot_epoch,
            } => write!(formatter, "schedule `{schedule_id}` slot {slot_epoch} already completed (at-most-once guard)"),
            Self::SlotNotDue {
                schedule_id,
                slot_epoch,
                now_tick,
            } => write!(formatter, "schedule `{schedule_id}` slot {slot_epoch} is not due at tick {now_tick}"),
            Self::AlreadyClaimed {
                schedule_id,
                slot_epoch,
                holder_node,
                lease_until_tick,
            } => write!(
                formatter,
                "schedule `{schedule_id}` slot {slot_epoch} is actively claimed by `{holder_node}` until tick {lease_until_tick}"
            ),
            Self::StaleFenceToken {
                schedule_id,
                required,
                presented,
            } => write!(
                formatter,
                "stale fence for schedule `{schedule_id}`: presented {presented:?}, required > {required:?}"
            ),
            Self::NoActiveClaim {
                schedule_id,
                slot_epoch,
            } => write!(formatter, "schedule `{schedule_id}` has no active claim for slot {slot_epoch}"),
            Self::HolderMismatch {
                schedule_id,
                expected,
                presented,
            } => {
                write!(formatter, "schedule `{schedule_id}` holder mismatch: expected `{expected}`, got `{presented}`")
            }
            Self::LeaseExpired {
                schedule_id,
                slot_epoch,
                lease_until_tick,
                now_tick,
            } => write!(
                formatter,
                "schedule `{schedule_id}` slot {slot_epoch} lease expired at {lease_until_tick} (now={now_tick})"
            ),
        }
    }
}

impl std::error::Error for DurableScheduleError {}

/// Pure, deterministic consensus-backed schedule registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DurableScheduleRegistry {
    logical_tick: u64,
    schedules: BTreeMap<String, DurableScheduleV1>,
    completed_slots: BTreeMap<(String, u64), CompletedSlotReceipt>,
}

impl DurableScheduleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    pub fn schedule(&self, schedule_id: &str) -> Option<&DurableScheduleV1> {
        self.schedules.get(schedule_id)
    }

    pub fn schedules(&self) -> &BTreeMap<String, DurableScheduleV1> {
        &self.schedules
    }

    pub fn is_slot_completed(&self, schedule_id: &str, slot_epoch: u64) -> bool {
        self.completed_slots.contains_key(&(schedule_id.to_owned(), slot_epoch))
    }

    pub fn completion_receipt(&self, schedule_id: &str, slot_epoch: u64) -> Option<&CompletedSlotReceipt> {
        self.completed_slots.get(&(schedule_id.to_owned(), slot_epoch))
    }

    /// Register a new validated [`DurableScheduleV1`].
    pub fn register(&mut self, schedule: DurableScheduleV1) -> Result<(), DurableScheduleError> {
        schedule.validate()?;
        if self.schedules.contains_key(&schedule.schedule_id) {
            return Err(DurableScheduleError::DuplicateSchedule(schedule.schedule_id));
        }
        if self.schedules.len() >= MAX_DURABLE_SCHEDULES {
            return Err(DurableScheduleError::CapacityExceeded(MAX_DURABLE_SCHEDULES));
        }
        self.schedules.insert(schedule.schedule_id.clone(), schedule);
        Ok(())
    }

    /// Advance logical fabric time to `now_tick`, expire elapsed trigger leases for automatic
    /// takeover, apply deterministic catch-up policies, and emit all due slots in sorted order.
    pub fn tick(&mut self, now_tick: u64) -> Result<ScheduleTickOutcome, DurableScheduleError> {
        self.advance_tick(now_tick)?;

        let mut expired_claims = Vec::new();
        let mut skipped_missed = BTreeMap::new();
        let mut due_slots = Vec::new();

        for schedule in self.schedules.values_mut() {
            if !schedule.enabled {
                continue;
            }

            // 1. Check active claim for lease expiry.
            if let Some(claim) = schedule.active_claim.as_ref() {
                if claim.lease_until_tick <= now_tick {
                    if let Some(expired) = schedule.active_claim.take() {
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
                    due_slots.push(DueScheduleSlot {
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
                CatchUpPolicy::SkipMissed => {
                    if latest_due == now_tick {
                        let skipped = total_in_window.saturating_sub(1);
                        if skipped > 0 {
                            skipped_missed.insert(schedule.schedule_id.clone(), skipped);
                        }
                        if self.completed_slots.contains_key(&(schedule.schedule_id.clone(), latest_due)) {
                            schedule.next_due_tick = next_future;
                        } else {
                            schedule.next_due_tick = latest_due;
                            due_slots.push(DueScheduleSlot {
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
                            skipped_missed.insert(schedule.schedule_id.clone(), total_in_window);
                        }
                        schedule.next_due_tick = next_future;
                    }
                }
                CatchUpPolicy::RunLatestOnce => {
                    let collapsed = total_in_window.saturating_sub(1);
                    if collapsed > 0 {
                        skipped_missed.insert(schedule.schedule_id.clone(), collapsed);
                    }
                    if self.completed_slots.contains_key(&(schedule.schedule_id.clone(), latest_due)) {
                        schedule.next_due_tick = next_future;
                    } else {
                        schedule.next_due_tick = latest_due;
                        due_slots.push(DueScheduleSlot {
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

        Ok(ScheduleTickOutcome {
            now_tick,
            expired_claims,
            skipped_missed,
            due_slots,
        })
    }

    /// Claim `(schedule_id, slot_epoch)` with monotonic Raft fence `(fence_term, fence_index)`.
    ///
    /// - Rejects duplicate execution if `(schedule_id, slot_epoch)` already completed.
    /// - Rejects off-cadence or already-skipped slots.
    /// - Rejects stale/equal `(fence_term, fence_index)`.
    /// - Rejects concurrent claim races while an unexpired claim holds the slot.
    /// - Automatically takes over when a previous holder's lease has expired (`<= now_tick`).
    pub fn claim_slot(
        &mut self,
        schedule_id: &str,
        slot_epoch: u64,
        holder_node: &str,
        fence_term: u64,
        fence_index: u64,
        now_tick: u64,
    ) -> Result<ScheduleTriggerClaim, DurableScheduleError> {
        if holder_node.trim().is_empty() {
            return Err(DurableScheduleError::InvalidSchedule("holder_node must not be empty".into()));
        }
        self.check_tick_monotonic(now_tick)?;

        if self.completed_slots.contains_key(&(schedule_id.to_owned(), slot_epoch)) {
            return Err(DurableScheduleError::SlotAlreadyCompleted {
                schedule_id: schedule_id.to_owned(),
                slot_epoch,
            });
        }
        if slot_epoch > now_tick {
            return Err(DurableScheduleError::SlotNotDue {
                schedule_id: schedule_id.to_owned(),
                slot_epoch,
                now_tick,
            });
        }

        let schedule = self
            .schedules
            .get(schedule_id)
            .ok_or_else(|| DurableScheduleError::ScheduleNotFound(schedule_id.to_owned()))?;
        if !schedule.enabled {
            return Err(DurableScheduleError::ScheduleDisabled(schedule_id.to_owned()));
        }
        if schedule.cadence.latest_slot_at_or_before(slot_epoch) != Some(slot_epoch) {
            return Err(DurableScheduleError::InvalidSchedule(format!(
                "slot {slot_epoch} does not align with cadence for schedule `{schedule_id}`"
            )));
        }
        let is_takeover_slot = schedule.pending_takeover_slot == Some(slot_epoch)
            || schedule
                .active_claim
                .as_ref()
                .is_some_and(|existing| existing.slot_epoch == slot_epoch && existing.lease_until_tick <= now_tick);
        if !is_takeover_slot && slot_epoch < schedule.next_due_tick {
            return Err(DurableScheduleError::SlotNotDue {
                schedule_id: schedule_id.to_owned(),
                slot_epoch,
                now_tick,
            });
        }

        let lease_until_tick = now_tick
            .checked_add(schedule.lease_ttl_ticks)
            .ok_or_else(|| DurableScheduleError::InvalidSchedule("lease_until_tick overflow".into()))?;

        let presented_fence = (fence_term, fence_index);
        let current_fence = (schedule.fence_term, schedule.fence_index);
        if presented_fence <= current_fence {
            return Err(DurableScheduleError::StaleFenceToken {
                schedule_id: schedule_id.to_owned(),
                required: current_fence,
                presented: presented_fence,
            });
        }

        let mut next_attempt = 1u64;
        if let Some(existing) = schedule.active_claim.as_ref() {
            if existing.lease_until_tick > now_tick {
                return Err(DurableScheduleError::AlreadyClaimed {
                    schedule_id: schedule_id.to_owned(),
                    slot_epoch: existing.slot_epoch,
                    holder_node: existing.holder_node.clone(),
                    lease_until_tick: existing.lease_until_tick,
                });
            }
            if existing.slot_epoch == slot_epoch {
                next_attempt = existing.attempt.saturating_add(1);
            }
        } else if schedule.pending_takeover_slot == Some(slot_epoch) {
            next_attempt = 2;
        }

        self.logical_tick = now_tick;
        let claim = ScheduleTriggerClaim {
            schedule_id: schedule_id.to_owned(),
            slot_epoch,
            fence_term,
            fence_index,
            holder_node: holder_node.to_owned(),
            claimed_at_tick: now_tick,
            lease_until_tick,
            attempt: next_attempt,
        };
        if let Some(schedule) = self.schedules.get_mut(schedule_id) {
            schedule.fence_term = fence_term;
            schedule.fence_index = fence_index;
            schedule.active_claim = Some(claim.clone());
            schedule.pending_takeover_slot = None;
        }
        Ok(claim)
    }

    /// Renew an active lease for `(schedule_id, slot_epoch)` held by `holder_node`.
    pub fn renew_claim(
        &mut self,
        schedule_id: &str,
        slot_epoch: u64,
        holder_node: &str,
        fence_term: u64,
        fence_index: u64,
        now_tick: u64,
    ) -> Result<ScheduleTriggerClaim, DurableScheduleError> {
        self.check_tick_monotonic(now_tick)?;
        let schedule = self
            .schedules
            .get(schedule_id)
            .ok_or_else(|| DurableScheduleError::ScheduleNotFound(schedule_id.to_owned()))?;
        let lease_until_tick = now_tick
            .checked_add(schedule.lease_ttl_ticks)
            .ok_or_else(|| DurableScheduleError::InvalidSchedule("lease_until_tick overflow".into()))?;
        verify_active_claim(schedule, schedule_id, slot_epoch, holder_node, fence_term, fence_index, now_tick)?;

        self.logical_tick = now_tick;
        let schedule = self
            .schedules
            .get_mut(schedule_id)
            .ok_or_else(|| DurableScheduleError::ScheduleNotFound(schedule_id.to_owned()))?;
        let claim = schedule.active_claim.as_mut().ok_or_else(|| DurableScheduleError::NoActiveClaim {
            schedule_id: schedule_id.to_owned(),
            slot_epoch,
        })?;
        claim.lease_until_tick = lease_until_tick;
        Ok(claim.clone())
    }

    /// Complete `(schedule_id, slot_epoch)` idempotently (at-most-once), enforcing exact fence,
    /// holder identity, and unexpired lease.
    pub fn complete_slot(
        &mut self,
        schedule_id: &str,
        slot_epoch: u64,
        holder_node: &str,
        fence_term: u64,
        fence_index: u64,
        receipt_ref: Option<String>,
        now_tick: u64,
    ) -> Result<CompletedSlotReceipt, DurableScheduleError> {
        self.check_tick_monotonic(now_tick)?;
        let key = (schedule_id.to_owned(), slot_epoch);
        if self.completed_slots.contains_key(&key) {
            return Err(DurableScheduleError::SlotAlreadyCompleted {
                schedule_id: schedule_id.to_owned(),
                slot_epoch,
            });
        }

        let schedule = self
            .schedules
            .get(schedule_id)
            .ok_or_else(|| DurableScheduleError::ScheduleNotFound(schedule_id.to_owned()))?;
        verify_active_claim(schedule, schedule_id, slot_epoch, holder_node, fence_term, fence_index, now_tick)?;

        self.logical_tick = now_tick;
        if let Some(schedule) = self.schedules.get_mut(schedule_id) {
            schedule.active_claim = None;
            schedule.pending_takeover_slot = None;
            schedule.last_completed_slot = Some(slot_epoch);
            schedule.last_receipt_ref = receipt_ref.clone();
            if let Some(next_slot) = schedule.cadence.next_slot_after(slot_epoch) {
                schedule.next_due_tick = next_slot;
            }
        }

        let receipt = CompletedSlotReceipt {
            schedule_id: schedule_id.to_owned(),
            slot_epoch,
            fence_term,
            fence_index,
            completed_by_node: holder_node.to_owned(),
            completed_at_tick: now_tick,
            receipt_ref,
        };
        self.completed_slots.insert(key, receipt.clone());
        Ok(receipt)
    }

    fn check_tick_monotonic(&self, now_tick: u64) -> Result<(), DurableScheduleError> {
        if now_tick < self.logical_tick {
            return Err(DurableScheduleError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        Ok(())
    }

    fn advance_tick(&mut self, now_tick: u64) -> Result<(), DurableScheduleError> {
        self.check_tick_monotonic(now_tick)?;
        self.logical_tick = now_tick;
        Ok(())
    }
}

fn verify_active_claim<'a>(
    schedule: &'a DurableScheduleV1,
    schedule_id: &str,
    slot_epoch: u64,
    holder_node: &str,
    fence_term: u64,
    fence_index: u64,
    now_tick: u64,
) -> Result<&'a ScheduleTriggerClaim, DurableScheduleError> {
    let required = (schedule.fence_term, schedule.fence_index);
    let presented = (fence_term, fence_index);
    if presented < required {
        return Err(DurableScheduleError::StaleFenceToken {
            schedule_id: schedule_id.to_owned(),
            required,
            presented,
        });
    }
    let Some(claim) = schedule.active_claim.as_ref() else {
        return Err(DurableScheduleError::NoActiveClaim {
            schedule_id: schedule_id.to_owned(),
            slot_epoch,
        });
    };
    if claim.slot_epoch != slot_epoch || (claim.fence_term, claim.fence_index) != presented {
        return Err(DurableScheduleError::StaleFenceToken {
            schedule_id: schedule_id.to_owned(),
            required: (claim.fence_term, claim.fence_index),
            presented,
        });
    }
    if claim.holder_node != holder_node {
        return Err(DurableScheduleError::HolderMismatch {
            schedule_id: schedule_id.to_owned(),
            expected: claim.holder_node.clone(),
            presented: holder_node.to_owned(),
        });
    }
    if now_tick >= claim.lease_until_tick {
        return Err(DurableScheduleError::LeaseExpired {
            schedule_id: schedule_id.to_owned(),
            slot_epoch,
            lease_until_tick: claim.lease_until_tick,
            now_tick,
        });
    }
    Ok(claim)
}
