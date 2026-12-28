//! Core state machine, assertion admission, explicit retraction, and observer registration.

use alloc::collections::*;

use super::faults::*;
use super::*;
use crate::datum::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Pure, deterministic federated Synit/SAM dataspace state machine (`#![no_std]` + `alloc`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FederatedDataspaceState {
    pub(super) logical_tick: u64,
    pub(super) assertions: BTreeMap<FederatedAssertionKey, FederatedAssertion>,
    pub(super) observers: BTreeSet<FederatedObserver>,
    pub(super) tombstones: BTreeMap<RevocationSubject, RevocationTombstone>,
    /// Inclusive highest `lease_epoch` retracted on disconnect per peer; every assertion with
    /// `lease_epoch <= retracted_through` is strictly rejected (including `u64::MAX`).
    pub(super) peer_retracted_through_epoch: BTreeMap<String, u64>,
}

impl FederatedDataspaceState {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    pub fn assertions(&self) -> &BTreeMap<FederatedAssertionKey, FederatedAssertion> {
        &self.assertions
    }

    pub fn observers(&self) -> &BTreeSet<FederatedObserver> {
        &self.observers
    }

    pub fn tombstones(&self) -> &BTreeMap<RevocationSubject, RevocationTombstone> {
        &self.tombstones
    }

    pub fn peer_min_epoch(&self, origin_node: &str) -> u64 {
        self.peer_retracted_through_epoch.get(origin_node).map_or(0, |epoch| epoch.saturating_add(1))
    }

    pub fn peer_retracted_through_epoch(&self, origin_node: &str) -> Option<u64> {
        self.peer_retracted_through_epoch.get(origin_node).copied()
    }

    /// Apply one [`FederatedOperation`] atomically and return deterministic observer notifications.
    pub fn apply(
        &mut self,
        operation: FederatedOperation,
    ) -> Result<Vec<FederatedNotification>, FederatedDataspaceError> {
        match operation {
            FederatedOperation::Assert(assertion) => self.apply_assert(assertion),
            FederatedOperation::Retract {
                origin_node,
                facet_id,
                value,
            } => self.apply_retract(&origin_node, &facet_id, &value),
            FederatedOperation::Observe(observer) => self.apply_observe(observer),
            FederatedOperation::Unobserve {
                observer_node,
                facet_id,
                pattern,
            } => {
                self.observers.remove(&FederatedObserver {
                    observer_node,
                    facet_id,
                    pattern,
                });
                Ok(Vec::new())
            }
            FederatedOperation::RenewLease {
                origin_node,
                facet_id,
                lease_epoch,
                new_expires_tick,
            } => {
                self.renew_facet_lease(&origin_node, &facet_id, lease_epoch, new_expires_tick)?;
                Ok(Vec::new())
            }
            FederatedOperation::Revoke(tombstone) => self.apply_revocation(tombstone),
        }
    }

    /// Admit a peer assertion tagged with `(origin_node, facet_id, lease_epoch,
    /// lease_expires_tick)`.
    ///
    /// Rejects expired leases, stale peer session epochs, and any assertion blocked by a
    /// [`RevocationTombstone`]. Notifies matching observers deterministically when a value becomes
    /// newly visible.
    pub fn apply_assert(
        &mut self,
        assertion: FederatedAssertion,
    ) -> Result<Vec<FederatedNotification>, FederatedDataspaceError> {
        check_token("origin_node", &assertion.origin_node)?;
        check_token("facet_id", &assertion.facet_id)?;
        if let Some(cap) = assertion.capability_id.as_deref() {
            check_token("capability_id", cap)?;
        }
        if assertion.lease_expires_tick <= self.logical_tick {
            return Err(FederatedDataspaceError::LeaseAlreadyExpired {
                now_tick: self.logical_tick,
                lease_expires_tick: assertion.lease_expires_tick,
            });
        }
        if let Some(retracted_through) = self.peer_retracted_through_epoch(&assertion.origin_node)
            && assertion.lease_epoch <= retracted_through
        {
            return Err(FederatedDataspaceError::StaleLeaseEpoch {
                origin_node: assertion.origin_node,
                min_epoch: retracted_through.saturating_add(1),
                presented_epoch: assertion.lease_epoch,
            });
        }
        self.check_tombstones(&assertion)?;

        let key = assertion.key();
        if let Some(existing) = self.assertions.get(&key)
            && assertion.lease_epoch < existing.lease_epoch
        {
            return Err(FederatedDataspaceError::StaleLeaseEpoch {
                origin_node: assertion.origin_node,
                min_epoch: existing.lease_epoch,
                presented_epoch: assertion.lease_epoch,
            });
        }
        if !self.assertions.contains_key(&key) && self.assertions.len() >= MAX_FEDERATED_ASSERTIONS {
            return Err(FederatedDataspaceError::CapacityExceeded("assertions"));
        }

        let was_visible = self.is_value_visible(&assertion.value);
        let origin_node = assertion.origin_node.clone();
        let origin_facet = assertion.facet_id.clone();
        let value = assertion.value.clone();
        self.assertions.insert(key, assertion);

        let mut notifications = Vec::new();
        if !was_visible {
            for observer in &self.observers {
                if crate::dataspace::staging::observe_value_matches(&observer.pattern, &value) {
                    notifications.push(FederatedNotification::Asserted {
                        observer_node: observer.observer_node.clone(),
                        observer_facet: observer.facet_id.clone(),
                        origin_node: origin_node.clone(),
                        origin_facet: origin_facet.clone(),
                        value: value.clone(),
                    });
                }
            }
        }
        Ok(notifications)
    }

    /// Explicitly retract one peer's facet-scoped assertion and notify matching observers if no
    /// other owner still asserts `value`.
    pub fn apply_retract(
        &mut self,
        origin_node: &str,
        facet_id: &str,
        value: &RuntimeValue,
    ) -> Result<Vec<FederatedNotification>, FederatedDataspaceError> {
        let key = FederatedAssertionKey {
            origin_node: origin_node.to_owned(),
            facet_id: facet_id.to_owned(),
            value_ref: value.value_ref().to_owned(),
        };
        let removed = self.assertions.remove(&key).ok_or(FederatedDataspaceError::AssertionNotFound(key))?;
        Ok(self.notify_disappeared(&[removed], RetractionReason::Explicit))
    }

    /// Register a peer observer and immediately emit `Asserted` notifications for every currently
    /// visible matching assertion (deduplicated per value, deterministic order).
    pub fn apply_observe(
        &mut self,
        observer: FederatedObserver,
    ) -> Result<Vec<FederatedNotification>, FederatedDataspaceError> {
        check_token("observer_node", &observer.observer_node)?;
        check_token("facet_id", &observer.facet_id)?;
        if !self.observers.contains(&observer) && self.observers.len() >= MAX_FEDERATED_OBSERVERS {
            return Err(FederatedDataspaceError::CapacityExceeded("observers"));
        }
        let mut notifications = Vec::new();
        let mut seen_values = BTreeSet::new();
        for assertion in self.assertions.values() {
            if crate::dataspace::staging::observe_value_matches(&observer.pattern, &assertion.value)
                && seen_values.insert(assertion.value.value_ref().to_owned())
            {
                notifications.push(FederatedNotification::Asserted {
                    observer_node: observer.observer_node.clone(),
                    observer_facet: observer.facet_id.clone(),
                    origin_node: assertion.origin_node.clone(),
                    origin_facet: assertion.facet_id.clone(),
                    value: assertion.value.clone(),
                });
            }
        }
        self.observers.insert(observer);
        Ok(notifications)
    }

    fn check_tombstones(&self, assertion: &FederatedAssertion) -> Result<(), FederatedDataspaceError> {
        let value_subject = RevocationSubject::ValueRef(assertion.value.value_ref().to_owned());
        if let Some(tombstone) = self.tombstones.get(&value_subject)
            && tombstone.blocks_assertion(assertion)
        {
            return Err(FederatedDataspaceError::RevokedByTombstone {
                subject: value_subject,
                tombstone_epoch: tombstone.revocation_epoch,
                presented_epoch: assertion.lease_epoch,
            });
        }
        if let Some(cap_id) = assertion.capability_id.as_deref() {
            let cap_subject = RevocationSubject::Capability(cap_id.to_owned());
            if let Some(tombstone) = self.tombstones.get(&cap_subject)
                && tombstone.blocks_assertion(assertion)
            {
                return Err(FederatedDataspaceError::RevokedByTombstone {
                    subject: cap_subject,
                    tombstone_epoch: tombstone.revocation_epoch,
                    presented_epoch: assertion.lease_epoch,
                });
            }
        }
        let facet_subject = RevocationSubject::PeerFacet {
            origin_node: assertion.origin_node.clone(),
            facet_id: assertion.facet_id.clone(),
        };
        if let Some(tombstone) = self.tombstones.get(&facet_subject)
            && tombstone.blocks_assertion(assertion)
        {
            return Err(FederatedDataspaceError::RevokedByTombstone {
                subject: facet_subject,
                tombstone_epoch: tombstone.revocation_epoch,
                presented_epoch: assertion.lease_epoch,
            });
        }
        Ok(())
    }
}
