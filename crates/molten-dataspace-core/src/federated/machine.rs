//! Core state machine, assertion admission, explicit retraction, and observer registration.

use alloc::collections::*;

use super::faults::*;
use super::filter::*;
use super::tenure::*;
use super::*;
use crate::datum::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Pure, deterministic federated Synit/SAM dataspace state machine (`#![no_std]` + `alloc`).
// r[impl molten.remote_dataspace.live_federated_mesh_sync]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FederatedState {
    pub(super) logical_tick: u64,
    pub(super) assertions: BTreeMap<FederatedAssertionKey, FederatedAssertion>,
    pub(super) observers: BTreeSet<FederatedObserver>,
    pub(super) tombstones: BTreeMap<RevocationSubject, RevocationTombstone>,
    /// Inclusive highest `lease_epoch` retracted on disconnect per peer; every assertion with
    /// `lease_epoch <= retracted_through` is strictly rejected (including `u64::MAX`).
    pub(super) peer_retracted_through_epoch: BTreeMap<String, u64>,
    /// Per-facet `(origin_node, facet_id)` monotonic session-generation fences.
    pub(super) facet_sessions: BTreeMap<(String, String), FacetSessionFence>,
    /// Configurable interest-pattern and per-peer quota bounds (clamped to hard ceilings).
    pub(super) interest_policy: FederatedInterestPolicy,
}

impl FederatedState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_interest_policy(policy: FederatedInterestPolicy) -> Self {
        Self {
            interest_policy: policy.clamped(),
            ..Self::default()
        }
    }

    pub const fn interest_policy(&self) -> FederatedInterestPolicy {
        self.interest_policy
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
    pub fn apply(&mut self, operation: FederatedOperation) -> Result<Vec<FederatedNotification>, FederatedError> {
        match operation {
            FederatedOperation::Assert(assertion) => self.apply_assert(assertion),
            FederatedOperation::Retract {
                origin_node,
                facet_id,
                value,
            } => self.apply_retract(
                FederatedFacetRef {
                    origin_node: &origin_node,
                    facet_id: &facet_id,
                },
                &value,
            ),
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
                self.renew_facet_lease(FacetLeaseRenewal {
                    origin_node: &origin_node,
                    facet_id: &facet_id,
                    lease_epoch,
                    new_expires_tick,
                })?;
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
    ) -> Result<Vec<FederatedNotification>, FederatedError> {
        let key = self.validate_assert_admission(&assertion)?;

        let was_visible = self.is_value_visible(&assertion.value);
        let origin_node = assertion.origin_node.clone();
        let origin_facet = assertion.facet_id.clone();
        let lease_epoch = assertion.lease_epoch;
        let value = assertion.value.clone();
        self.assertions.insert(key, assertion);
        let fence_key = (origin_node.clone(), origin_facet.clone());
        let prior = self.facet_sessions.get(&fence_key).copied().unwrap_or_default();
        if lease_epoch > prior.active_generation {
            self.facet_sessions.insert(fence_key, FacetSessionFence {
                active_generation: lease_epoch,
                fenced_through_generation: prior.fenced_through_generation,
            });
        }
        debug_assert!(self.assertions.len() <= MAX_FEDERATED_ASSERTIONS);
        debug_assert!(self.is_value_visible(&value));
        if was_visible {
            Ok(Vec::new())
        } else {
            Ok(self.notify_newly_visible(
                FederatedFacetRef {
                    origin_node: &origin_node,
                    facet_id: &origin_facet,
                },
                &value,
            ))
        }
    }

    fn validate_assert_admission(
        &self,
        assertion: &FederatedAssertion,
    ) -> Result<FederatedAssertionKey, FederatedError> {
        check_token(molten_preserves_core::view::FieldLabel("origin_node"), &assertion.origin_node)?;
        check_token(molten_preserves_core::view::FieldLabel("facet_id"), &assertion.facet_id)?;
        if let Some(cap) = assertion.capability_id.as_deref() {
            check_token(molten_preserves_core::view::FieldLabel("capability_id"), cap)?;
        }
        if assertion.lease_expires_tick <= self.logical_tick {
            return Err(FederatedError::LeaseAlreadyExpired {
                now_tick: self.logical_tick,
                lease_expires_tick: assertion.lease_expires_tick,
            });
        }
        if let Some(retracted_through) = self.peer_retracted_through_epoch(&assertion.origin_node)
            && assertion.lease_epoch <= retracted_through
        {
            return Err(FederatedError::StaleLeaseEpoch {
                origin_node: assertion.origin_node.clone(),
                min_epoch: retracted_through.saturating_add(1),
                presented_epoch: assertion.lease_epoch,
            });
        }
        if let Some(fence) = self.facet_session_fence(FederatedFacetRef {
            origin_node: &assertion.origin_node,
            facet_id: &assertion.facet_id,
        }) && fence.is_stale(assertion.lease_epoch)
        {
            return Err(FederatedError::StaleLeaseEpoch {
                origin_node: assertion.origin_node.clone(),
                min_epoch: fence.min_admitted_generation(),
                presented_epoch: assertion.lease_epoch,
            });
        }
        super::observe::check_tombstones(self, assertion)?;

        let key = assertion.key();
        if let Some(existing) = self.assertions.get(&key)
            && assertion.lease_epoch < existing.lease_epoch
        {
            return Err(FederatedError::StaleLeaseEpoch {
                origin_node: assertion.origin_node.clone(),
                min_epoch: existing.lease_epoch,
                presented_epoch: assertion.lease_epoch,
            });
        }
        if !self.assertions.contains_key(&key) {
            if self.assertions.len() >= MAX_FEDERATED_ASSERTIONS {
                return Err(FederatedError::CapacityExceeded("assertions"));
            }
            let peer_count = self.assertions.keys().filter(|k| k.origin_node == assertion.origin_node).count();
            if peer_count >= self.interest_policy.max_assertions_per_peer {
                return Err(FederatedError::CapacityExceeded("peer-assertions"));
            }
        }
        debug_assert!(assertion.lease_expires_tick > self.logical_tick);
        debug_assert_eq!(key.origin_node, assertion.origin_node);
        Ok(key)
    }

    fn notify_newly_visible(&self, origin: FederatedFacetRef<'_>, value: &RuntimeValue) -> Vec<FederatedNotification> {
        self.observers
            .iter()
            .filter(|observer| crate::dataspace::staging::observe_value_matches(&observer.pattern, value))
            .map(|observer| FederatedNotification::Asserted {
                observer_node: observer.observer_node.clone(),
                observer_facet: observer.facet_id.clone(),
                origin_node: origin.origin_node.to_owned(),
                origin_facet: origin.facet_id.to_owned(),
                value: value.clone(),
            })
            .collect()
    }

    /// Explicitly retract one peer's facet-scoped assertion and notify matching observers if no
    /// other owner still asserts `value`.
    pub fn apply_retract(
        &mut self,
        facet: FederatedFacetRef<'_>,
        value: &RuntimeValue,
    ) -> Result<Vec<FederatedNotification>, FederatedError> {
        let key = FederatedAssertionKey {
            origin_node: facet.origin_node.to_owned(),
            facet_id: facet.facet_id.to_owned(),
            value_ref: value.value_ref().to_owned(),
        };
        let removed = self.assertions.remove(&key).ok_or(FederatedError::AssertionNotFound(key))?;
        Ok(self.notify_disappeared(&[removed], RetractionReason::Explicit))
    }

    pub fn apply_assert_authorized(
        &mut self,
        grant: &FederatedNamespaceGrant,
        assertion: FederatedAssertion,
    ) -> Result<Vec<FederatedNotification>, FederatedError> {
        super::observe::admit_authorized_assertion(self, grant, assertion)
    }

    /// Capability-checked observe registration: validates pattern bounds & namespace grant
    /// fail-closed before mutating state.
    pub fn apply_observe_authorized(
        &mut self,
        grant: &FederatedNamespaceGrant,
        observer: FederatedObserver,
    ) -> Result<Vec<FederatedNotification>, FederatedError> {
        super::observe::admit_authorized_subscription(self, grant, observer)
    }

    /// Register a peer observer and immediately emit `Asserted` notifications for every currently
    /// visible matching assertion (deduplicated per value, deterministic order).
    pub fn apply_observe(&mut self, observer: FederatedObserver) -> Result<Vec<FederatedNotification>, FederatedError> {
        super::observe::register_subscription(self, observer)
    }
}
