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

pub use self::bisect::MAX_RECONCILE_DEPTH;
pub use self::bisect::MAX_RECONCILE_LEAF_ITEMS;
pub use self::bisect::PairReconcileReport;
pub use self::bisect::RangeBound;
pub use self::bisect::RangeBounds;
pub use self::bisect::RangeDiffAction;
pub use self::bisect::RangeSummary;
pub use self::bisect::ReconcileKey;
pub use self::bisect::reconcile_pair_deterministic;
pub use self::checksum::AntiEntropyApplyReport;
pub use self::checksum::AntiEntropyDigest;
pub use self::checksum::SignedAntiEntropyDigest;
pub use self::checksum::compute_digest_mac;
pub use self::faults::FederatedDataspaceError;
pub use self::filter::FederatedInterestPolicy;
pub use self::filter::FederatedNamespaceGrant;
pub use self::filter::MAX_ASSERTIONS_PER_PEER;
pub use self::filter::MAX_INTEREST_PATTERN_BYTES;
pub use self::filter::MAX_SUBSCRIPTIONS_PER_PEER;
pub use self::filter::admit_assertion_against_grant;
pub use self::filter::admit_observer_against_grant;
pub use self::filter::validate_interest_pattern;
pub use self::filter::value_record_label;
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
pub use self::tenure::FacetCleanupInput;
pub use self::tenure::FacetCleanupReport;
pub use self::tenure::FacetSessionFence;
pub use self::transfer::FacetHandoffReport;

pub const MAX_FEDERATED_ASSERTIONS: usize = 8_192;
pub const MAX_FEDERATED_OBSERVERS: usize = 4_096;
pub const MAX_REVOCATION_TOMBSTONES: usize = 8_192;
