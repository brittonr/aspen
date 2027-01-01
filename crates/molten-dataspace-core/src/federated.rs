//! Federated Synit/SAM dataspace with lease-bound facet retraction and monotonic revocation
//! tombstones (`#![no_std]` + `alloc`).
//!
//! Supports multi-peer `Assert` / `Retract` / `Observe` assertions tagged with
//! `(origin_node, facet_id, lease_epoch, lease_expires_tick)`, atomic `retract_peer_session` and
//! `expire_leases(now_tick)` with deterministic observer notification, and monotonic
//! [`RevocationTombstone`] records so revoked capabilities and assertions can never be resurrected
//! by stale gossip replays.

#[path = "federated/sync/reconcile.rs"]
mod bisect;
#[path = "federated/sync/digest.rs"]
mod checksum;
#[path = "federated/sync/faults.rs"]
mod faults;
#[path = "federated/sync/interest.rs"]
mod filter;
#[path = "federated/lifecycle.rs"]
mod lifecycle;
#[path = "federated/machine.rs"]
mod machine;
#[path = "federated/model.rs"]
mod model;
#[path = "federated/ops/observe.rs"]
mod observe;
#[path = "federated/tenure/model.rs"]
mod tenure;
#[path = "federated/tenure/cleanup.rs"]
mod tenureops;
#[cfg(test)]
#[path = "federated/cases/core.rs"]
mod tests;
#[cfg(test)]
#[path = "federated/cases/sync.rs"]
mod testsync;
#[path = "federated/sync/handoff.rs"]
mod transfer;

pub use self::bisect::*;
pub use self::checksum::*;
pub use self::faults::*;
pub use self::filter::*;
pub use self::machine::*;
pub use self::model::*;
pub use self::tenure::*;
pub use self::transfer::*;

pub const MAX_FEDERATED_ASSERTIONS: usize = 8_192;
pub const MAX_FEDERATED_OBSERVERS: usize = 4_096;
pub const MAX_REVOCATION_TOMBSTONES: usize = 8_192;
