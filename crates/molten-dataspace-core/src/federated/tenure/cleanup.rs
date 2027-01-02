use alloc::borrow::ToOwned;

use super::faults::*;
use super::machine::*;
use super::model::*;
use super::tenure::*;

struct FacetDisconnectCleanup {
    origin_node: alloc::string::String,
    facet_id: alloc::string::String,
    session_generation: u64,
}

struct FacetLeaseExpiredCleanup {
    origin_node: alloc::string::String,
    facet_id: alloc::string::String,
    now_tick: u64,
}

impl FederatedState {
    /// Returns the per-facet session fence for `(origin_node, facet_id)` if tracked.
    pub fn facet_session_fence(&self, facet: FederatedFacetRef<'_>) -> Option<FacetSessionFence> {
        self.facet_sessions.get(&(facet.origin_node.to_owned(), facet.facet_id.to_owned())).copied()
    }

    /// Executes an atomic per-facet cleanup turn (`Disconnect`, `LeaseExpired`, or
    /// `AuthorityRevoked`) attributed strictly to [`RuntimeTurnCause::Cleanup`], retracting every
    /// assertion owned by `(origin_node, facet_id)` while leaving sibling facets intact.
    pub fn apply_facet_cleanup(&mut self, input: FacetCleanupInput) -> Result<FacetCleanupReport, FederatedError> {
        match input {
            FacetCleanupInput::Disconnect {
                origin_node,
                facet_id,
                session_generation,
            } => self.cleanup_facet_disconnect(FacetDisconnectCleanup {
                origin_node,
                facet_id,
                session_generation,
            }),
            FacetCleanupInput::LeaseExpired {
                origin_node,
                facet_id,
                now_tick,
            } => self.cleanup_facet_lease_expired(FacetLeaseExpiredCleanup {
                origin_node,
                facet_id,
                now_tick,
            }),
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
        cleanup: FacetDisconnectCleanup,
    ) -> Result<FacetCleanupReport, FederatedError> {
        let FacetDisconnectCleanup {
            origin_node,
            facet_id,
            session_generation,
        } = cleanup;
        check_token(molten_preserves_core::view::FieldLabel("origin_node"), &origin_node)?;
        check_token(molten_preserves_core::view::FieldLabel("facet_id"), &facet_id)?;
        let keys: alloc::vec::Vec<FederatedAssertionKey> = self
            .assertions
            .iter()
            .filter(|(k, a)| {
                k.origin_node == origin_node && k.facet_id == facet_id && a.lease_epoch <= session_generation
            })
            .map(|(k, _)| k.clone())
            .collect();
        let mut removed = alloc::vec::Vec::with_capacity(keys.len());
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
        debug_assert!(next_fenced >= session_generation);
        debug_assert_eq!(removed.len(), keys.len());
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
        cleanup: FacetLeaseExpiredCleanup,
    ) -> Result<FacetCleanupReport, FederatedError> {
        let FacetLeaseExpiredCleanup {
            origin_node,
            facet_id,
            now_tick,
        } = cleanup;
        check_token(molten_preserves_core::view::FieldLabel("origin_node"), &origin_node)?;
        check_token(molten_preserves_core::view::FieldLabel("facet_id"), &facet_id)?;
        if now_tick < self.logical_tick {
            return Err(FederatedError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        self.logical_tick = now_tick;
        let keys: alloc::vec::Vec<FederatedAssertionKey> = self
            .assertions
            .iter()
            .filter(|(k, a)| k.origin_node == origin_node && k.facet_id == facet_id && a.lease_expires_tick <= now_tick)
            .map(|(k, _)| k.clone())
            .collect();
        let mut removed = alloc::vec::Vec::with_capacity(keys.len());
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
        debug_assert_eq!(self.logical_tick, now_tick);
        debug_assert_eq!(removed.len(), keys.len());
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

    fn cleanup_facet_revoked(&mut self, cleanup: FacetRevocationCleanup) -> Result<FacetCleanupReport, FederatedError> {
        let FacetRevocationCleanup {
            origin_node,
            facet_id,
            revocation_epoch,
            capability_id,
            revoked_by_node,
            revoked_at_tick,
            reason,
        } = cleanup;
        check_token(molten_preserves_core::view::FieldLabel("origin_node"), &origin_node)?;
        check_token(molten_preserves_core::view::FieldLabel("facet_id"), &facet_id)?;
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
        let retracted_keys: alloc::vec::Vec<FederatedAssertionKey> =
            before_keys.into_iter().filter(|k| !self.assertions.contains_key(k)).collect();
        debug_assert!(next_fenced >= revocation_epoch);
        debug_assert!(!notifications.is_empty());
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

    /// Produces the full-state [`super::AntiEntropyDigest`] summarizing assertions, tombstones, and
    /// monotonic session fences.
    pub fn anti_entropy_digest(&self, origin_node: impl Into<alloc::string::String>) -> super::AntiEntropyDigest {
        super::checksum::build_anti_entropy_digest(self, origin_node)
    }

    /// Applies an anti-entropy delta: merges monotonic session fences and revocation tombstones
    /// FIRST, prunes any newly fenced local assertions, and then merges assertions
    /// deterministically.
    pub fn apply_anti_entropy_delta(
        &mut self,
        tombstones: alloc::vec::Vec<RevocationTombstone>,
        facet_fences: alloc::vec::Vec<((alloc::string::String, alloc::string::String), FacetSessionFence)>,
        peer_retracted_epochs: alloc::vec::Vec<(alloc::string::String, u64)>,
        assertions: alloc::vec::Vec<FederatedAssertion>,
    ) -> Result<super::AntiEntropyApplyReport, FederatedError> {
        super::checksum::apply_anti_entropy_delta(self, tombstones, facet_fences, peer_retracted_epochs, assertions)
    }
}
