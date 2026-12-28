//! Federated Synit/SAM dataspace with lease-bound facet retraction and monotonic revocation
//! tombstones (`#![no_std]` + `alloc`).
//!
//! Supports multi-peer `Assert` / `Retract` / `Observe` assertions tagged with
//! `(origin_node, facet_id, lease_epoch, lease_expires_tick)`, atomic `retract_peer_session` and
//! `expire_leases(now_tick)` with deterministic observer notification, and monotonic
//! [`RevocationTombstone`] records so revoked capabilities and assertions can never be resurrected
//! by stale gossip replays.

mod faults;
mod lifecycle;
mod machine;
mod model;
#[cfg(test)]
mod tests;

pub use self::faults::FederatedDataspaceError;
pub use self::machine::FederatedDataspaceState;
pub use self::model::FederatedAssertion;
pub use self::model::FederatedAssertionKey;
pub use self::model::FederatedNotification;
pub use self::model::FederatedObserver;
pub use self::model::FederatedOperation;
pub use self::model::GossipMergeReport;
pub use self::model::RetractionReason;
pub use self::model::RevocationSubject;
pub use self::model::RevocationTombstone;

pub const MAX_FEDERATED_ASSERTIONS: usize = 8_192;
pub const MAX_FEDERATED_OBSERVERS: usize = 4_096;
pub const MAX_REVOCATION_TOMBSTONES: usize = 8_192;
