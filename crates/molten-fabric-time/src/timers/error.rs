/// Typed errors returned by [`super::DurableScheduleRegistry`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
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
