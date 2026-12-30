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

#[path = "durable_schedule/claims.rs"]
mod claims;
#[path = "durable_schedule/error.rs"]
mod fault;
#[path = "durable_schedule/model.rs"]
mod model;
#[path = "durable_schedule/cadence.rs"]
mod period;
#[path = "durable_schedule/registry.rs"]
mod registry;

pub use self::claims::SlotLeaseRequest;
pub use self::fault::DurableScheduleError;
pub use self::model::CalendarSlotSpec;
pub use self::model::CompletedSlotReceipt;
pub use self::model::DURABLE_SCHEDULE_SCHEMA;
pub use self::model::DueScheduleSlot;
pub use self::model::DurableScheduleV1;
pub use self::model::IntervalSpec;
pub use self::model::MAX_DURABLE_SCHEDULES;
pub use self::model::ScheduleTickOutcome;
pub use self::model::ScheduleTriggerClaim;
pub use self::period::CatchUpPolicy;
pub use self::period::ScheduleCadence;
pub use self::registry::DurableScheduleRegistry;
