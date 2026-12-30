//! Atomic per-facet disconnect/expiry/revocation cleanup and session-generation fencing
//! (`#![no_std]` + `alloc`).
//!
//! Every remote peer facet `(origin_node, facet_id)` carries a monotonic session generation fence.
//! An explicit `Disconnect`, `LeaseExpired`, or `AuthorityRevoked` input atomically retracts every
//! assertion owned by that facet in one deterministic [`RuntimeTurnCause::Cleanup`] turn, leaves
//! sibling facets untouched, and fences stale-generation frames from ever resurrecting state.
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use super::faults::*;
use super::machine::*;
use super::model::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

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

struct FacetRevocationCleanup {
    origin_node: String,
    facet_id: String,
    revocation_epoch: u64,
    capability_id: Option<String>,
    revoked_by_node: String,
    revoked_at_tick: u64,
    reason: String,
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

impl FederatedDataspaceState {
    /// Returns the per-facet session fence for `(origin_node, facet_id)` if tracked.
    pub fn facet_session_fence(&self, origin_node: &str, facet_id: &str) -> Option<FacetSessionFence> {
        self.facet_sessions.get(&(origin_node.to_owned(), facet_id.to_owned())).copied()
    }

    /// Executes an atomic per-facet cleanup turn (`Disconnect`, `LeaseExpired`, or
    /// `AuthorityRevoked`) attributed strictly to [`RuntimeTurnCause::Cleanup`], retracting every
    /// assertion owned by `(origin_node, facet_id)` while leaving sibling facets intact.
    pub fn apply_facet_cleanup(
        &mut self,
        input: FacetCleanupInput,
    ) -> Result<FacetCleanupReport, FederatedDataspaceError> {
        match input {
            FacetCleanupInput::Disconnect {
                origin_node,
                facet_id,
                session_generation,
            } => self.cleanup_facet_disconnect(origin_node, facet_id, session_generation),
            FacetCleanupInput::LeaseExpired {
                origin_node,
                facet_id,
                now_tick,
            } => self.cleanup_facet_lease_expired(origin_node, facet_id, now_tick),
            FacetCleanupInput::AuthorityRevoked {
                origin_node,
                facet_id,
                revocation_epoch,
                capability_id,
                revoked_by_node,
                revoked_at_tick,
                reason,
            } => self.cleanup_facet_revoked(FacetRevocationCleanup {
                origin_node,
                facet_id,
                revocation_epoch,
                capability_id,
                revoked_by_node,
                revoked_at_tick,
                reason,
            }),
        }
    }

    fn cleanup_facet_disconnect(
        &mut self,
        origin_node: String,
        facet_id: String,
        session_generation: u64,
    ) -> Result<FacetCleanupReport, FederatedDataspaceError> {
        check_token("origin_node", &origin_node)?;
        check_token("facet_id", &facet_id)?;
        let keys: Vec<FederatedAssertionKey> = self
            .assertions
            .iter()
            .filter(|(k, a)| {
                k.origin_node == origin_node && k.facet_id == facet_id && a.lease_epoch <= session_generation
            })
            .map(|(k, _)| k.clone())
            .collect();
        let mut removed = Vec::with_capacity(keys.len());
        let mut highest_fenced = session_generation;
        for key in &keys {
            if let Some(assertion) = self.assertions.remove(key) {
                highest_fenced = highest_fenced.max(assertion.lease_epoch);
                removed.push(assertion);
            }
        }
        let fence_key = (origin_node.clone(), facet_id.clone());
        let prior = self.facet_sessions.get(&fence_key).copied().unwrap_or_default();
        let next_fenced = prior.fenced_through_generation.map_or(highest_fenced, |prev| prev.max(highest_fenced));
        self.facet_sessions.insert(fence_key, FacetSessionFence {
            active_generation: prior.active_generation.max(next_fenced),
            fenced_through_generation: Some(next_fenced),
        });
        self.observers.retain(|obs| !(obs.observer_node == origin_node && obs.facet_id == facet_id));
        let notifications = self.notify_disappeared(&removed, RetractionReason::PeerSessionDisconnected);
        Ok(FacetCleanupReport {
            turn_cause: crate::journal::causality::RuntimeTurnCause::Cleanup,
            origin_node,
            facet_id,
            reason: RetractionReason::PeerSessionDisconnected,
            retracted_keys: keys,
            fenced_through_generation: Some(next_fenced),
            notifications,
        })
    }

    fn cleanup_facet_lease_expired(
        &mut self,
        origin_node: String,
        facet_id: String,
        now_tick: u64,
    ) -> Result<FacetCleanupReport, FederatedDataspaceError> {
        check_token("origin_node", &origin_node)?;
        check_token("facet_id", &facet_id)?;
        if now_tick < self.logical_tick {
            return Err(FederatedDataspaceError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        self.logical_tick = now_tick;
        let keys: Vec<FederatedAssertionKey> = self
            .assertions
            .iter()
            .filter(|(k, a)| k.origin_node == origin_node && k.facet_id == facet_id && a.lease_expires_tick <= now_tick)
            .map(|(k, _)| k.clone())
            .collect();
        let mut removed = Vec::with_capacity(keys.len());
        let mut max_expired_gen: Option<u64> = None;
        for key in &keys {
            if let Some(assertion) = self.assertions.remove(key) {
                max_expired_gen =
                    Some(max_expired_gen.map_or(assertion.lease_epoch, |prev| prev.max(assertion.lease_epoch)));
                removed.push(assertion);
            }
        }
        let fence_key = (origin_node.clone(), facet_id.clone());
        let mut fenced_through = self.facet_sessions.get(&fence_key).and_then(|f| f.fenced_through_generation);
        if let Some(expired_gen) = max_expired_gen {
            let prior = self.facet_sessions.get(&fence_key).copied().unwrap_or_default();
            let next = prior.fenced_through_generation.map_or(expired_gen, |p| p.max(expired_gen));
            self.facet_sessions.insert(fence_key, FacetSessionFence {
                active_generation: prior.active_generation.max(next),
                fenced_through_generation: Some(next),
            });
            fenced_through = Some(next);
        }
        let notifications = self.notify_disappeared(&removed, RetractionReason::LeaseExpired);
        Ok(FacetCleanupReport {
            turn_cause: crate::journal::causality::RuntimeTurnCause::Cleanup,
            origin_node,
            facet_id,
            reason: RetractionReason::LeaseExpired,
            retracted_keys: keys,
            fenced_through_generation: fenced_through,
            notifications,
        })
    }

    fn cleanup_facet_revoked(
        &mut self,
        cleanup: FacetRevocationCleanup,
    ) -> Result<FacetCleanupReport, FederatedDataspaceError> {
        let FacetRevocationCleanup {
            origin_node,
            facet_id,
            revocation_epoch,
            capability_id,
            revoked_by_node,
            revoked_at_tick,
            reason,
        } = cleanup;
        check_token("origin_node", &origin_node)?;
        check_token("facet_id", &facet_id)?;
        let before_keys: alloc::collections::BTreeSet<FederatedAssertionKey> = self
            .assertions
            .keys()
            .filter(|k| k.origin_node == origin_node && k.facet_id == facet_id)
            .cloned()
            .collect();
        let mut notifications = self.apply_revocation(RevocationTombstone {
            subject: RevocationSubject::PeerFacet {
                origin_node: origin_node.clone(),
                facet_id: facet_id.clone(),
            },
            revocation_epoch,
            revoked_by_node: revoked_by_node.clone(),
            revoked_at_tick,
            reason: reason.clone(),
        })?;
        if let Some(cap_id) = capability_id {
            let mut cap_notes = self.apply_revocation(RevocationTombstone {
                subject: RevocationSubject::Capability(cap_id),
                revocation_epoch,
                revoked_by_node,
                revoked_at_tick,
                reason,
            })?;
            notifications.append(&mut cap_notes);
        }
        let fence_key = (origin_node.clone(), facet_id.clone());
        let prior = self.facet_sessions.get(&fence_key).copied().unwrap_or_default();
        let next_fenced = prior.fenced_through_generation.map_or(revocation_epoch, |prev| prev.max(revocation_epoch));
        self.facet_sessions.insert(fence_key, FacetSessionFence {
            active_generation: prior.active_generation.max(next_fenced),
            fenced_through_generation: Some(next_fenced),
        });
        self.observers.retain(|obs| !(obs.observer_node == origin_node && obs.facet_id == facet_id));
        let retracted_keys: Vec<FederatedAssertionKey> =
            before_keys.into_iter().filter(|k| !self.assertions.contains_key(k)).collect();
        Ok(FacetCleanupReport {
            turn_cause: crate::journal::causality::RuntimeTurnCause::Cleanup,
            origin_node,
            facet_id,
            reason: RetractionReason::RevocationTombstone,
            retracted_keys,
            fenced_through_generation: Some(next_fenced),
            notifications,
        })
    }
}
