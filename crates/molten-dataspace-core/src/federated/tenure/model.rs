//! Atomic per-facet disconnect/expiry/revocation cleanup and session-generation fencing
//! (`#![no_std]` + `alloc`).
//!
//! Every remote peer facet `(origin_node, facet_id)` carries a monotonic session generation fence.
//! An explicit `Disconnect`, `LeaseExpired`, or `AuthorityRevoked` input atomically retracts every
//! assertion owned by that facet in one deterministic [`RuntimeTurnCause::Cleanup`] turn, leaves
//! sibling facets untouched, and fences stale-generation frames from ever resurrecting state.
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use super::model::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Borrowed `(origin_node, facet_id)` reference identifying one remote peer facet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FederatedFacetRef<'a> {
    pub origin_node: &'a str,
    pub facet_id: &'a str,
}

/// Parameters for renewing a federated facet's lease expiry at a given epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FacetLeaseRenewal<'a> {
    pub origin_node: &'a str,
    pub facet_id: &'a str,
    pub lease_epoch: u64,
    pub new_expires_tick: u64,
}

/// Per-facet monotonic generation fence tracked on `(origin_node, facet_id)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct FacetSessionFence {
    pub active_generation: u64,
    pub fenced_through_generation: Option<u64>,
}

impl FacetSessionFence {
    /// Returns `true` if `presented_generation` is strictly fenced out.
    pub const fn is_stale(&self, presented_generation: u64) -> bool {
        if let Some(fenced_through) = self.fenced_through_generation
            && presented_generation <= fenced_through
        {
            return true;
        }
        presented_generation < self.active_generation
    }

    /// Minimum generation currently eligible for admission on this facet.
    pub const fn min_admitted_generation(&self) -> u64 {
        let fenced_min = match self.fenced_through_generation {
            Some(epoch) => epoch.saturating_add(1),
            None => 0,
        };
        if fenced_min > self.active_generation {
            fenced_min
        } else {
            self.active_generation
        }
    }

    /// Monotonically merges a remote peer's fence watermark for anti-entropy convergence.
    pub const fn merge_watermark(&self, other: Self) -> Self {
        let active_generation = if other.active_generation > self.active_generation {
            other.active_generation
        } else {
            self.active_generation
        };
        let fenced_through_generation = match (self.fenced_through_generation, other.fenced_through_generation) {
            (Some(a), Some(b)) => Some(if a >= b { a } else { b }),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        Self {
            active_generation,
            fenced_through_generation,
        }
    }
}

/// Explicit per-facet cleanup trigger processed in one atomic [`RuntimeTurnCause::Cleanup`] turn.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FacetCleanupInput {
    Disconnect {
        origin_node: String,
        facet_id: String,
        session_generation: u64,
    },
    LeaseExpired {
        origin_node: String,
        facet_id: String,
        now_tick: u64,
    },
    AuthorityRevoked {
        origin_node: String,
        facet_id: String,
        revocation_epoch: u64,
        capability_id: Option<String>,
        revoked_by_node: String,
        revoked_at_tick: u64,
        reason: String,
    },
}

pub(super) struct FacetRevocationCleanup {
    pub(super) origin_node: String,
    pub(super) facet_id: String,
    pub(super) revocation_epoch: u64,
    pub(super) capability_id: Option<String>,
    pub(super) revoked_by_node: String,
    pub(super) revoked_at_tick: u64,
    pub(super) reason: String,
}

/// Deterministic outcome of an atomic per-facet cleanup turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacetCleanupReport {
    pub turn_cause: crate::journal::causality::RuntimeTurnCause,
    pub origin_node: String,
    pub facet_id: String,
    pub reason: RetractionReason,
    pub retracted_keys: Vec<FederatedAssertionKey>,
    pub fenced_through_generation: Option<u64>,
    pub notifications: Vec<FederatedNotification>,
}
