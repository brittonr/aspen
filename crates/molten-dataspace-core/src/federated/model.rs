//! Pure value types for federated Synit/SAM assertions, observers, tombstones, and reports.

use super::*;
use crate::datum::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Unique key identifying one peer's facet-scoped assertion in [`super::FederatedDataspaceState`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FederatedAssertionKey {
    pub origin_node: String,
    pub facet_id: String,
    pub value_ref: String,
}

/// A multi-peer Synit/SAM assertion tagged with peer origin, facet, lease epoch, and logical
/// expiry.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FederatedAssertion {
    pub origin_node: String,
    pub facet_id: String,
    pub lease_epoch: u64,
    pub lease_expires_tick: u64,
    pub capability_id: Option<String>,
    pub value: RuntimeValue,
}

impl FederatedAssertion {
    pub fn key(&self) -> FederatedAssertionKey {
        FederatedAssertionKey {
            origin_node: self.origin_node.clone(),
            facet_id: self.facet_id.clone(),
            value_ref: self.value.value_ref().to_owned(),
        }
    }
}

/// A peer-scoped Synit/SAM observer registered against a Preserves routing pattern.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FederatedObserver {
    pub observer_node: String,
    pub facet_id: String,
    pub pattern: RuntimeValue,
}

/// Target of a monotonic [`RevocationTombstone`].
///
/// - [`Self::ValueRef`] and [`Self::Capability`] permanently block resurrection of the revoked
///   value or capability across all gossip replays.
/// - [`Self::PeerFacet`] blocks every assertion from `(origin_node, facet_id)` with `lease_epoch <=
///   revocation_epoch`, preventing stale replays from that facet session while allowing a strictly
///   newer session epoch to re-establish.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum RevocationSubject {
    ValueRef(String),
    Capability(String),
    PeerFacet { origin_node: String, facet_id: String },
}

/// Monotonic revocation tombstone ensuring revoked capabilities/assertions cannot be resurrected
/// by stale gossip replays.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RevocationTombstone {
    pub subject: RevocationSubject,
    pub revocation_epoch: u64,
    pub revoked_by_node: String,
    pub revoked_at_tick: u64,
    pub reason: String,
}

impl RevocationTombstone {
    /// Returns `true` if this tombstone forbids admitting `assertion`.
    pub fn blocks_assertion(&self, assertion: &FederatedAssertion) -> bool {
        match &self.subject {
            RevocationSubject::ValueRef(value_ref) => assertion.value.value_ref() == value_ref,
            RevocationSubject::Capability(cap_id) => assertion.capability_id.as_deref() == Some(cap_id.as_str()),
            RevocationSubject::PeerFacet { origin_node, facet_id } => {
                assertion.origin_node == *origin_node
                    && assertion.facet_id == *facet_id
                    && assertion.lease_epoch <= self.revocation_epoch
            }
        }
    }
}

/// Reason a federated assertion was retracted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RetractionReason {
    Explicit,
    PeerSessionDisconnected,
    LeaseExpired,
    RevocationTombstone,
}

/// Deterministic notification emitted to observers when assertion visibility changes.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FederatedNotification {
    Asserted {
        observer_node: String,
        observer_facet: String,
        origin_node: String,
        origin_facet: String,
        value: RuntimeValue,
    },
    Retracted {
        observer_node: String,
        observer_facet: String,
        origin_node: String,
        origin_facet: String,
        value: RuntimeValue,
        reason: RetractionReason,
    },
    Revoked {
        subject: RevocationSubject,
        revocation_epoch: u64,
        retracted_count: usize,
    },
}

/// High-level federated dataspace operation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FederatedOperation {
    Assert(FederatedAssertion),
    Retract {
        origin_node: String,
        facet_id: String,
        value: RuntimeValue,
    },
    Observe(FederatedObserver),
    Unobserve {
        observer_node: String,
        facet_id: String,
        pattern: RuntimeValue,
    },
    RenewLease {
        origin_node: String,
        facet_id: String,
        lease_epoch: u64,
        new_expires_tick: u64,
    },
    Revoke(RevocationTombstone),
}

/// Deterministic report returned by [`super::FederatedDataspaceState::merge_gossip`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GossipMergeReport {
    pub tombstones_applied: usize,
    pub stale_tombstones_ignored: usize,
    pub assertions_accepted: usize,
    pub assertions_rejected: Vec<(FederatedAssertionKey, FederatedDataspaceError)>,
    pub notifications: Vec<FederatedNotification>,
}
