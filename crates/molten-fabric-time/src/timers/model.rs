pub const DURABLE_SCHEDULE_SCHEMA: &str = "aspen.durable-schedule.v1";
pub const MAX_DURABLE_SCHEDULES: usize = 2_048;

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

/// One due slot emitted by [`super::DurableScheduleLedger::tick`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueScheduleSlot {
    pub schedule_id: String,
    pub target_job: String,
    pub slot_epoch: u64,
    pub is_takeover: bool,
    pub missed_slots_collapsed: u64,
}

/// Deterministic summary returned by [`super::DurableScheduleLedger::tick`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleTickOutcome {
    pub now_tick: u64,
    pub expired_claims: Vec<ScheduleTriggerClaim>,
    pub skipped_missed: std::collections::BTreeMap<String, u64>,
    pub due_slots: Vec<DueScheduleSlot>,
}

/// Consensus-replicated durable schedule definition (`aspen.durable-schedule.v1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableScheduleV1 {
    pub schema: String,
    pub schedule_id: String,
    pub target_job: String,
    pub cadence: super::ScheduleCadence,
    pub catch_up: super::CatchUpPolicy,
    pub lease_ttl_ticks: u64,
    pub enabled: bool,
    pub next_due_tick: u64,
    pub last_completed_slot: Option<u64>,
    pub last_receipt_ref: Option<String>,
    pub active_claim: Option<ScheduleTriggerClaim>,
    pub pending_takeover_slot: Option<u64>,
    pub fence_term: u64,
    pub fence_index: u64,
    pub required_capabilities: std::collections::BTreeSet<String>,
}

/// Configuration for constructing an interval [`DurableScheduleV1`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntervalSpec {
    pub schedule_id: String,
    pub target_job: String,
    pub every_ticks: u64,
    pub first_due_tick: u64,
    pub lease_ttl_ticks: u64,
    pub catch_up: super::CatchUpPolicy,
}

/// Configuration for constructing a calendar-slot [`DurableScheduleV1`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarSlotSpec {
    pub schedule_id: String,
    pub target_job: String,
    pub slot_width_ticks: u64,
    pub cycle_slots: u64,
    pub active_slots: std::collections::BTreeSet<u64>,
    pub epoch_anchor_ticks: u64,
    pub start_tick: u64,
    pub lease_ttl_ticks: u64,
    pub catch_up: super::CatchUpPolicy,
}

impl DurableScheduleV1 {
    /// Construct a new interval schedule starting at `first_due_tick`.
    pub fn new_interval(spec: IntervalSpec) -> Result<Self, super::DurableScheduleError> {
        let IntervalSpec {
            schedule_id,
            target_job,
            every_ticks,
            first_due_tick,
            lease_ttl_ticks,
            catch_up,
        } = spec;
        let schedule = Self {
            schema: DURABLE_SCHEDULE_SCHEMA.to_owned(),
            schedule_id,
            target_job,
            cadence: super::ScheduleCadence::Interval {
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
            required_capabilities: std::collections::BTreeSet::new(),
        };
        schedule.validate()?;
        debug_assert_eq!(schedule.schema, DURABLE_SCHEDULE_SCHEMA);
        debug_assert_eq!(schedule.next_due_tick, first_due_tick);
        Ok(schedule)
    }

    /// Construct a new calendar-slot schedule aligned to the first slot at or after `start_tick`.
    pub fn new_calendar_slot(spec: CalendarSlotSpec) -> Result<Self, super::DurableScheduleError> {
        let CalendarSlotSpec {
            schedule_id,
            target_job,
            slot_width_ticks,
            cycle_slots,
            active_slots,
            epoch_anchor_ticks,
            start_tick,
            lease_ttl_ticks,
            catch_up,
        } = spec;
        let cadence = super::ScheduleCadence::CalendarSlot {
            slot_width_ticks,
            cycle_slots,
            active_slots,
            epoch_anchor_ticks,
        };
        cadence.validate()?;
        let next_due_tick = cadence.first_slot_at_or_after(start_tick).ok_or_else(|| {
            super::DurableScheduleError::InvalidSchedule("calendar cadence overflowed tick domain".into())
        })?;
        let schedule = Self {
            schema: DURABLE_SCHEDULE_SCHEMA.to_owned(),
            schedule_id,
            target_job,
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
            required_capabilities: std::collections::BTreeSet::new(),
        };
        schedule.validate()?;
        debug_assert_eq!(schedule.schema, DURABLE_SCHEDULE_SCHEMA);
        debug_assert!(schedule.next_due_tick >= start_tick);
        Ok(schedule)
    }

    pub fn validate(&self) -> Result<(), super::DurableScheduleError> {
        if self.schema != DURABLE_SCHEDULE_SCHEMA {
            return Err(super::DurableScheduleError::InvalidSchedule(format!(
                "invalid schema `{}`, expected `{DURABLE_SCHEDULE_SCHEMA}`",
                self.schema
            )));
        }
        if self.schedule_id.trim().is_empty() {
            return Err(super::DurableScheduleError::InvalidSchedule("schedule_id must not be empty".into()));
        }
        if self.target_job.trim().is_empty() {
            return Err(super::DurableScheduleError::InvalidSchedule("target_job must not be empty".into()));
        }
        if self.lease_ttl_ticks == 0 {
            return Err(super::DurableScheduleError::InvalidSchedule(
                "lease_ttl_ticks must be greater than zero".into(),
            ));
        }
        debug_assert_eq!(self.schema, DURABLE_SCHEDULE_SCHEMA);
        debug_assert!(self.lease_ttl_ticks > 0);
        self.cadence.validate()
    }
}
