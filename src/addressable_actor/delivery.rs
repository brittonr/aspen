//! Actor ingress through the existing durable coordination-delivery owner.
//!
//! This adapter adds no mailbox, authority store or semantic journal. Operator admission
//! binds the exact preview before Local mutates; native callback state is the semantic commit.

mod bridge;
mod native;
mod timers;

#[cfg(test)]
mod tests;

use molten_core::coordination_delivery::*;
pub use native::Commit;

use self::bridge::*;
use crate::coordination_delivery::DeliveryCommitPort;
use crate::fabric_time::TimerClockAdapter;
use crate::node_service_hosting::AuthorityPort;
use crate::system_extension::SystemExtensionExecutor;

/// Finite consumer and timer bound, not a promise of unbounded actor storage.
pub const MAX_REQUESTS: usize = 128;

pub struct Bridge<C: TimerClockAdapter> {
    local: crate::coordination_delivery::Local,
    manifest: DispatchManifest,
    policy: DispatchRule,
    time_profile: crate::fabric_time::AdmittedTimeProfile,
    time_admission_ref: String,
    timers: timers::Scheduler<C>,
    status: ObservedStatus,
}

/// A queue identifier paired with a delivery item reference.
#[derive(Debug, Clone, Copy)]
pub struct QueueItemRef<'a> {
    pub queue_id: &'a str,
    pub item_ref: &'a str,
}

#[derive(Debug)]
#[octet::sealed_enum]
pub enum Acknowledgement {
    Committed {
        receipt_ref: String,
        status: crate::coordination_delivery::ServiceStatus,
    },
    /// Read from Local; the terminal service was not called a second time.
    AlreadyAcknowledged { state_ref: String, delivery_id: String },
}
