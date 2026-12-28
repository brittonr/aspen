//! Federated Synit/SAM dataspace with lease-bound facet retraction and monotonic revocation
//! tombstones (`#![no_std]` + `alloc`).
//!
//! Supports multi-peer `Assert` / `Retract` / `Observe` assertions tagged with
//! `(origin_node, facet_id, lease_epoch, lease_expires_tick)`, atomic `retract_peer_session` and
//! `expire_leases(now_tick)` with deterministic observer notification, and monotonic
//! [`RevocationTombstone`] records so revoked capabilities and assertions can never be resurrected
//! by stale gossip replays.

mod digest;
mod faults;
mod handoff;
mod interest;
mod lifecycle;
mod machine;
mod model;
mod reconcile;
mod session;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_sync;

pub use self::digest::AntiEntropyApplyReport;
pub use self::digest::AntiEntropyDigest;
pub use self::digest::SignedAntiEntropyDigest;
pub use self::digest::compute_digest_mac;
pub use self::faults::FederatedDataspaceError;
pub use self::handoff::FacetHandoffReport;
pub use self::interest::FederatedInterestPolicy;
pub use self::interest::FederatedNamespaceGrant;
pub use self::interest::MAX_ASSERTIONS_PER_PEER;
pub use self::interest::MAX_INTEREST_PATTERN_BYTES;
pub use self::interest::MAX_SUBSCRIPTIONS_PER_PEER;
pub use self::interest::admit_assertion_against_grant;
pub use self::interest::admit_observer_against_grant;
pub use self::interest::validate_interest_pattern;
pub use self::interest::value_record_label;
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
pub use self::reconcile::MAX_RECONCILE_DEPTH;
pub use self::reconcile::MAX_RECONCILE_LEAF_ITEMS;
pub use self::reconcile::PairReconcileReport;
pub use self::reconcile::RangeBound;
pub use self::reconcile::RangeBounds;
pub use self::reconcile::RangeDiffAction;
pub use self::reconcile::RangeSummary;
pub use self::reconcile::ReconcileKey;
pub use self::reconcile::reconcile_pair_deterministic;
pub use self::session::FacetCleanupInput;
pub use self::session::FacetCleanupReport;
pub use self::session::FacetSessionFence;

pub const MAX_FEDERATED_ASSERTIONS: usize = 8_192;
pub const MAX_FEDERATED_OBSERVERS: usize = 4_096;
pub const MAX_REVOCATION_TOMBSTONES: usize = 8_192;
