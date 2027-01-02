//! Lease renewal, peer disconnect retraction, expiry, revocation tombstones, and gossip merge.

use alloc::collections::*;

use super::faults::*;
use super::*;
use crate::datum::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

impl FederatedState {
    /// Renew lease expiry for every live assertion belonging to `(origin_node, facet_id)` at
    /// `lease_epoch`.
    pub fn renew_facet_lease(&mut self, renewal: FacetLeaseRenewal<'_>) -> Result<u64, FederatedError> {
        let FacetLeaseRenewal {
            origin_node,
            facet_id,
            lease_epoch,
            new_expires_tick,
        } = renewal;
        if new_expires_tick <= self.logical_tick {
            return Err(FederatedError::LeaseAlreadyExpired {
                now_tick: self.logical_tick,
                lease_expires_tick: new_expires_tick,
            });
        }
        if let Some(retracted_through) = self.peer_retracted_through_epoch(origin_node)
            && lease_epoch <= retracted_through
        {
            return Err(FederatedError::StaleLeaseEpoch {
                origin_node: origin_node.to_owned(),
                min_epoch: retracted_through.saturating_add(1),
                presented_epoch: lease_epoch,
            });
        }
        if let Some(fence) = self.facet_session_fence(FederatedFacetRef { origin_node, facet_id })
            && fence.is_stale(lease_epoch)
        {
            return Err(FederatedError::StaleLeaseEpoch {
                origin_node: origin_node.to_owned(),
                min_epoch: fence.min_admitted_generation(),
                presented_epoch: lease_epoch,
            });
        }
        let mut renewed = 0_u64;
        for assertion in self.assertions.values_mut() {
            if assertion.origin_node == origin_node
                && assertion.facet_id == facet_id
                && assertion.lease_epoch == lease_epoch
            {
                assertion.lease_expires_tick = new_expires_tick;
                renewed = renewed.saturating_add(1);
            }
        }
        debug_assert!(new_expires_tick > self.logical_tick);
        debug_assert!(renewed <= self.assertions.len() as u64);
        Ok(renewed)
    }

    /// Atomically retract every assertion and observer owned by a disconnected peer `origin_node`,
    /// advance the peer's minimum admitted session epoch so stale replays from the dropped session
    /// cannot resurrect, and notify all surviving matching observers deterministically.
    pub fn retract_peer_session(&mut self, origin_node: &str) -> Vec<FederatedNotification> {
        let keys_to_remove: Vec<FederatedAssertionKey> =
            self.assertions.keys().filter(|key| key.origin_node == origin_node).cloned().collect();

        let mut max_seen_epoch = self.peer_retracted_through_epoch(origin_node).unwrap_or(0);
        let mut removed = Vec::with_capacity(keys_to_remove.len());
        for key in keys_to_remove {
            if let Some(assertion) = self.assertions.remove(&key) {
                if assertion.lease_epoch > max_seen_epoch {
                    max_seen_epoch = assertion.lease_epoch;
                }
                removed.push(assertion);
            }
        }
        self.peer_retracted_through_epoch.insert(origin_node.to_owned(), max_seen_epoch);

        // Remove observers owned by the disconnected peer before notifying survivors.
        self.observers.retain(|observer| observer.observer_node != origin_node);

        self.notify_disappeared(&removed, RetractionReason::PeerSessionDisconnected)
    }

    /// Advance logical fabric time to `now_tick` and atomically retract every assertion whose
    /// `lease_expires_tick <= now_tick`, notifying matching observers deterministically whenever
    /// a value's visible owner count reaches zero.
    pub fn expire_leases(&mut self, now_tick: u64) -> Result<Vec<FederatedNotification>, FederatedError> {
        if now_tick < self.logical_tick {
            return Err(FederatedError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        self.logical_tick = now_tick;

        let expired_keys: Vec<FederatedAssertionKey> = self
            .assertions
            .iter()
            .filter(|(_, assertion)| assertion.lease_expires_tick <= now_tick)
            .map(|(key, _)| key.clone())
            .collect();
        let expired_count = expired_keys.len();
        let mut removed = Vec::with_capacity(expired_count);
        for key in expired_keys {
            if let Some(assertion) = self.assertions.remove(&key) {
                removed.push(assertion);
            }
        }
        debug_assert_eq!(self.logical_tick, now_tick);
        debug_assert_eq!(removed.len(), expired_count);
        Ok(self.notify_disappeared(&removed, RetractionReason::LeaseExpired))
    }

    /// Install or monotonically advance a [`RevocationTombstone`], atomically retracting every
    /// live assertion blocked by it and notifying surviving matching observers.
    pub fn apply_revocation(
        &mut self,
        tombstone: RevocationTombstone,
    ) -> Result<Vec<FederatedNotification>, FederatedError> {
        check_token(molten_preserves_core::view::FieldLabel("revoked_by_node"), &tombstone.revoked_by_node)?;
        if let Some(existing) = self.tombstones.get(&tombstone.subject)
            && tombstone.revocation_epoch < existing.revocation_epoch
        {
            return Err(FederatedError::StaleRevocationEpoch {
                subject: tombstone.subject,
                current_epoch: existing.revocation_epoch,
                presented_epoch: tombstone.revocation_epoch,
            });
        }
        if !self.tombstones.contains_key(&tombstone.subject) && self.tombstones.len() >= MAX_REVOCATION_TOMBSTONES {
            return Err(FederatedError::CapacityExceeded("tombstones"));
        }

        let blocked_keys: Vec<FederatedAssertionKey> = self
            .assertions
            .iter()
            .filter(|(_, assertion)| tombstone.blocks_assertion(assertion))
            .map(|(key, _)| key.clone())
            .collect();
        let mut removed = Vec::with_capacity(blocked_keys.len());
        for key in blocked_keys {
            if let Some(assertion) = self.assertions.remove(&key) {
                removed.push(assertion);
            }
        }

        let subject = tombstone.subject.clone();
        let revocation_epoch = tombstone.revocation_epoch;
        let retracted_count = removed.len();
        self.tombstones.insert(subject.clone(), tombstone);

        let mut notifications = self.notify_disappeared(&removed, RetractionReason::RevocationTombstone);
        notifications.push(FederatedNotification::Revoked {
            subject,
            revocation_epoch,
            retracted_count,
        });
        debug_assert!(self.tombstones.len() <= MAX_REVOCATION_TOMBSTONES);
        debug_assert!(!notifications.is_empty());
        Ok(notifications)
    }

    /// Merge a gossip batch of tombstones and assertions deterministically.
    ///
    /// Tombstones are always applied first so stale gossip replays arriving in the same or later
    /// batches can never resurrect revoked capabilities or assertions. Any non-stale tombstone
    /// failure (such as [`FederatedError::CapacityExceeded`]) fails the batch closed
    /// without admitting any assertions.
    pub fn merge_gossip(
        &mut self,
        tombstones: Vec<RevocationTombstone>,
        assertions: Vec<FederatedAssertion>,
    ) -> Result<GossipMergeReport, FederatedError> {
        let mut report = GossipMergeReport::default();

        for tombstone in tombstones {
            match self.apply_revocation(tombstone) {
                Ok(mut notes) => {
                    report.tombstones_applied = report.tombstones_applied.saturating_add(1);
                    report.notifications.append(&mut notes);
                }
                Err(FederatedError::StaleRevocationEpoch { .. }) => {
                    report.stale_tombstones_ignored = report.stale_tombstones_ignored.saturating_add(1);
                }
                Err(fatal) => {
                    return Err(fatal);
                }
            }
        }

        for assertion in assertions {
            let key = assertion.key();
            match self.apply_assert(assertion) {
                Ok(mut notes) => {
                    report.assertions_accepted = report.assertions_accepted.saturating_add(1);
                    report.notifications.append(&mut notes);
                }
                Err(err) => {
                    report.assertions_rejected.push((key, err));
                }
            }
        }

        debug_assert!(self.tombstones.len() <= MAX_REVOCATION_TOMBSTONES);
        debug_assert!(self.assertions.len() <= MAX_FEDERATED_ASSERTIONS);
        Ok(report)
    }

    pub(super) fn is_value_visible(&self, value: &RuntimeValue) -> bool {
        self.assertions.values().any(|assertion| assertion.value == *value)
    }

    pub(super) fn notify_disappeared(
        &self,
        removed: &[FederatedAssertion],
        reason: RetractionReason,
    ) -> Vec<FederatedNotification> {
        let max_notifications = removed
            .len()
            .min(MAX_FEDERATED_ASSERTIONS)
            .saturating_mul(self.observers.len().min(MAX_FEDERATED_OBSERVERS));
        let mut notifications = Vec::with_capacity(max_notifications);
        let mut notified_values = BTreeSet::new();
        for assertion in removed {
            if self.is_value_visible(&assertion.value) {
                continue;
            }
            if !notified_values.insert(assertion.value.value_ref()) {
                continue;
            }
            for observer in &self.observers {
                if notifications.len() >= max_notifications {
                    break;
                }
                if crate::dataspace::staging::observe_value_matches(&observer.pattern, &assertion.value) {
                    notifications.push(FederatedNotification::Retracted {
                        observer_node: observer.observer_node.clone(),
                        observer_facet: observer.facet_id.clone(),
                        origin_node: assertion.origin_node.clone(),
                        origin_facet: assertion.facet_id.clone(),
                        value: assertion.value.clone(),
                        reason,
                    });
                }
            }
        }
        debug_assert!(notifications.len() <= max_notifications);
        debug_assert!(notified_values.len() <= removed.len());
        notifications
    }

    /// Reconnect-before-expiry session handoff on `(origin_node, facet_id)`.
    ///
    /// Atomically fences `..new_generation`, retracts every old-generation assertion not refreshed
    /// by `replacement_assertions`, and admits the replacement set at `new_generation` in one
    /// deterministic turn without ghost assertions.
    pub fn handoff_facet_session(
        &mut self,
        facet: FederatedFacetRef<'_>,
        new_generation: u64,
        replacement_assertions: Vec<FederatedAssertion>,
    ) -> Result<FacetHandoffReport, FederatedError> {
        super::transfer::execute_facet_handoff(self, facet, new_generation, replacement_assertions)
    }
}
