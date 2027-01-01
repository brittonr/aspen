//! Consensus-backed durable timer / cron / trigger scheduler (`DurableScheduleLedger`).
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

mod claims;
#[path = "timers/error.rs"]
mod fault;
mod model;
#[path = "timers/cadence.rs"]
mod period;
mod registry;

pub use self::claims::*;
pub use self::fault::*;
pub use self::model::*;
pub use self::period::*;
pub use self::registry::*;
