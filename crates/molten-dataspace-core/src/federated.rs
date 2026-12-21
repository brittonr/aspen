//! Federated Synit/SAM dataspace with lease-bound facet retraction and monotonic revocation
//! tombstones (`#![no_std]` + `alloc`).
//!
//! Supports multi-peer `Assert` / `Retract` / `Observe` assertions tagged with
//! `(origin_node, facet_id, lease_epoch, lease_expires_tick)`, atomic `retract_peer_session` and
//! `expire_leases(now_tick)` with deterministic observer notification, and monotonic
//! [`RevocationTombstone`] records so revoked capabilities and assertions can never be resurrected
//! by stale gossip replays.

use alloc::collections::BTreeMap;
use alloc::collections::BTreeSet;

use crate::dataspace::facets::validate_facet_token;
use crate::dataspace::staging::observe_value_matches;
use crate::datum::RuntimeValue;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub const MAX_FEDERATED_ASSERTIONS: usize = 8_192;
pub const MAX_FEDERATED_OBSERVERS: usize = 4_096;
pub const MAX_REVOCATION_TOMBSTONES: usize = 8_192;

/// Unique key identifying one peer's facet-scoped assertion in [`FederatedDataspaceState`].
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

/// Deterministic report returned by [`FederatedDataspaceState::merge_gossip`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GossipMergeReport {
    pub tombstones_applied: usize,
    pub stale_tombstones_ignored: usize,
    pub assertions_accepted: usize,
    pub assertions_rejected: Vec<(FederatedAssertionKey, FederatedDataspaceError)>,
    pub notifications: Vec<FederatedNotification>,
}

/// Typed errors returned by [`FederatedDataspaceState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FederatedDataspaceError {
    InvalidIdentifier {
        label: &'static str,
        detail: String,
    },
    TickRegression {
        current_tick: u64,
        presented_tick: u64,
    },
    LeaseAlreadyExpired {
        now_tick: u64,
        lease_expires_tick: u64,
    },
    StaleLeaseEpoch {
        origin_node: String,
        min_epoch: u64,
        presented_epoch: u64,
    },
    RevokedByTombstone {
        subject: RevocationSubject,
        tombstone_epoch: u64,
        presented_epoch: u64,
    },
    StaleRevocationEpoch {
        subject: RevocationSubject,
        current_epoch: u64,
        presented_epoch: u64,
    },
    AssertionNotFound(FederatedAssertionKey),
    CapacityExceeded(&'static str),
}

impl core::fmt::Display for FederatedDataspaceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidIdentifier { label, detail } => write!(formatter, "invalid {label}: {detail}"),
            Self::TickRegression {
                current_tick,
                presented_tick,
            } => write!(formatter, "logical tick {presented_tick} regressed below {current_tick}"),
            Self::LeaseAlreadyExpired {
                now_tick,
                lease_expires_tick,
            } => write!(formatter, "assertion lease already expired at tick {lease_expires_tick} (now={now_tick})"),
            Self::StaleLeaseEpoch {
                origin_node,
                min_epoch,
                presented_epoch,
            } => write!(
                formatter,
                "stale lease_epoch {presented_epoch} for peer `{origin_node}` (minimum admitted epoch is {min_epoch})"
            ),
            Self::RevokedByTombstone {
                subject,
                tombstone_epoch,
                presented_epoch,
            } => write!(
                formatter,
                "assertion blocked by revocation tombstone {subject:?} at epoch {tombstone_epoch} (presented epoch {presented_epoch})"
            ),
            Self::StaleRevocationEpoch {
                subject,
                current_epoch,
                presented_epoch,
            } => write!(
                formatter,
                "stale revocation_epoch {presented_epoch} for {subject:?} (current monotonic epoch is {current_epoch})"
            ),
            Self::AssertionNotFound(key) => {
                write!(
                    formatter,
                    "federated assertion ({}, {}, {}) not found",
                    key.origin_node, key.facet_id, key.value_ref
                )
            }
            Self::CapacityExceeded(label) => write!(formatter, "federated dataspace capacity exceeded for {label}"),
        }
    }
}

impl core::error::Error for FederatedDataspaceError {}

/// Pure, deterministic federated Synit/SAM dataspace state machine (`#![no_std]` + `alloc`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FederatedDataspaceState {
    logical_tick: u64,
    assertions: BTreeMap<FederatedAssertionKey, FederatedAssertion>,
    observers: BTreeSet<FederatedObserver>,
    tombstones: BTreeMap<RevocationSubject, RevocationTombstone>,
    /// Inclusive highest `lease_epoch` retracted on disconnect per peer; every assertion with
    /// `lease_epoch <= retracted_through` is strictly rejected (including `u64::MAX`).
    peer_retracted_through_epoch: BTreeMap<String, u64>,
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
                if observe_value_matches(&observer.pattern, &value) {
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
            if observe_value_matches(&observer.pattern, &assertion.value)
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

    /// Renew lease expiry for every live assertion belonging to `(origin_node, facet_id)` at
    /// `lease_epoch`.
    pub fn renew_facet_lease(
        &mut self,
        origin_node: &str,
        facet_id: &str,
        lease_epoch: u64,
        new_expires_tick: u64,
    ) -> Result<usize, FederatedDataspaceError> {
        if new_expires_tick <= self.logical_tick {
            return Err(FederatedDataspaceError::LeaseAlreadyExpired {
                now_tick: self.logical_tick,
                lease_expires_tick: new_expires_tick,
            });
        }
        if let Some(retracted_through) = self.peer_retracted_through_epoch(origin_node)
            && lease_epoch <= retracted_through
        {
            return Err(FederatedDataspaceError::StaleLeaseEpoch {
                origin_node: origin_node.to_owned(),
                min_epoch: retracted_through.saturating_add(1),
                presented_epoch: lease_epoch,
            });
        }
        let mut renewed = 0usize;
        for assertion in self.assertions.values_mut() {
            if assertion.origin_node == origin_node
                && assertion.facet_id == facet_id
                && assertion.lease_epoch == lease_epoch
            {
                assertion.lease_expires_tick = new_expires_tick;
                renewed = renewed.saturating_add(1);
            }
        }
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
    pub fn expire_leases(&mut self, now_tick: u64) -> Result<Vec<FederatedNotification>, FederatedDataspaceError> {
        if now_tick < self.logical_tick {
            return Err(FederatedDataspaceError::TickRegression {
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
        let mut removed = Vec::with_capacity(expired_keys.len());
        for key in expired_keys {
            if let Some(assertion) = self.assertions.remove(&key) {
                removed.push(assertion);
            }
        }
        Ok(self.notify_disappeared(&removed, RetractionReason::LeaseExpired))
    }

    /// Install or monotonically advance a [`RevocationTombstone`], atomically retracting every
    /// live assertion blocked by it and notifying surviving matching observers.
    pub fn apply_revocation(
        &mut self,
        tombstone: RevocationTombstone,
    ) -> Result<Vec<FederatedNotification>, FederatedDataspaceError> {
        check_token("revoked_by_node", &tombstone.revoked_by_node)?;
        if let Some(existing) = self.tombstones.get(&tombstone.subject)
            && tombstone.revocation_epoch < existing.revocation_epoch
        {
            return Err(FederatedDataspaceError::StaleRevocationEpoch {
                subject: tombstone.subject,
                current_epoch: existing.revocation_epoch,
                presented_epoch: tombstone.revocation_epoch,
            });
        }
        if !self.tombstones.contains_key(&tombstone.subject) && self.tombstones.len() >= MAX_REVOCATION_TOMBSTONES {
            return Err(FederatedDataspaceError::CapacityExceeded("tombstones"));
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
        Ok(notifications)
    }

    /// Merge a gossip batch of tombstones and assertions deterministically.
    ///
    /// Tombstones are always applied first so stale gossip replays arriving in the same or later
    /// batches can never resurrect revoked capabilities or assertions. Any non-stale tombstone
    /// failure (such as [`FederatedDataspaceError::CapacityExceeded`]) fails the batch closed
    /// without admitting any assertions.
    pub fn merge_gossip(
        &mut self,
        tombstones: Vec<RevocationTombstone>,
        assertions: Vec<FederatedAssertion>,
    ) -> Result<GossipMergeReport, FederatedDataspaceError> {
        let mut report = GossipMergeReport::default();

        for tombstone in tombstones {
            match self.apply_revocation(tombstone) {
                Ok(mut notes) => {
                    report.tombstones_applied = report.tombstones_applied.saturating_add(1);
                    report.notifications.append(&mut notes);
                }
                Err(FederatedDataspaceError::StaleRevocationEpoch { .. }) => {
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

        Ok(report)
    }

    fn is_value_visible(&self, value: &RuntimeValue) -> bool {
        self.assertions.values().any(|assertion| assertion.value == *value)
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

    fn notify_disappeared(
        &self,
        removed: &[FederatedAssertion],
        reason: RetractionReason,
    ) -> Vec<FederatedNotification> {
        let mut notifications = Vec::new();
        let mut notified_values = BTreeSet::new();
        for assertion in removed {
            if self.is_value_visible(&assertion.value) {
                continue;
            }
            if !notified_values.insert(assertion.value.value_ref().to_owned()) {
                continue;
            }
            for observer in &self.observers {
                if observe_value_matches(&observer.pattern, &assertion.value) {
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
        notifications
    }
}

fn check_token(label: &'static str, value: &str) -> Result<(), FederatedDataspaceError> {
    validate_facet_token(label, value).map_err(|err| FederatedDataspaceError::InvalidIdentifier {
        label,
        detail: format!("{err}"),
    })
}

#[cfg(test)]
mod tests {
    use molten_preserves_core::build::record;
    use molten_preserves_core::build::string;

    use super::*;
    use crate::predicates::RuntimePattern;

    fn service_val(service: &str, host: &str) -> RuntimeValue {
        RuntimeValue::new(record("service-ready", vec![string(service), string(host)]))
    }

    fn wildcard_pattern() -> RuntimeValue {
        RuntimeValue::new(RuntimePattern::wildcard("any").to_value())
    }

    #[test]
    fn federated_dataspace_retracts_all_facets_atomically_on_peer_disconnect_and_lease_expiry() {
        let mut ds = FederatedDataspaceState::new();

        // aspen1 observes all assertions via wildcard pattern.
        let initial_obs = ds
            .apply_observe(FederatedObserver {
                observer_node: "aspen1".into(),
                facet_id: "monitor".into(),
                pattern: wildcard_pattern(),
            })
            .expect("register observer");
        assert!(initial_obs.is_empty());

        // aspen3 asserts two facet-scoped values at lease_epoch 1, expiring at tick 100.
        let v_a = service_val("build-cache", "aspen3");
        let v_b = service_val("gpu-worker", "aspen3");
        let shared = service_val("shared-dns", "cluster");

        let n1 = ds
            .apply_assert(FederatedAssertion {
                origin_node: "aspen3".into(),
                facet_id: "facet-1".into(),
                lease_epoch: 1,
                lease_expires_tick: 100,
                capability_id: None,
                value: v_a.clone(),
            })
            .expect("assert v_a");
        assert_eq!(n1.len(), 1);
        ds.apply_assert(FederatedAssertion {
            origin_node: "aspen3".into(),
            facet_id: "facet-2".into(),
            lease_epoch: 1,
            lease_expires_tick: 100,
            capability_id: None,
            value: v_b.clone(),
        })
        .expect("assert v_b");

        // Both aspen3 and aspen2 assert `shared`; retracting aspen3 must NOT hide `shared`!
        ds.apply_assert(FederatedAssertion {
            origin_node: "aspen3".into(),
            facet_id: "facet-3".into(),
            lease_epoch: 1,
            lease_expires_tick: 100,
            capability_id: None,
            value: shared.clone(),
        })
        .expect("aspen3 assert shared");
        ds.apply_assert(FederatedAssertion {
            origin_node: "aspen2".into(),
            facet_id: "dns".into(),
            lease_epoch: 1,
            lease_expires_tick: 50,
            capability_id: None,
            value: shared.clone(),
        })
        .expect("aspen2 assert shared");

        // Atomic peer disconnect for aspen3 retracts all 3 aspen3 assertions; aspen1 gets
        // Retracted notifications ONLY for v_a and v_b (NOT shared, which aspen2 still holds).
        let disconnect_notes = ds.retract_peer_session("aspen3");
        assert_eq!(disconnect_notes.len(), 2);
        assert!(disconnect_notes.iter().all(|n| matches!(
            n,
            FederatedNotification::Retracted {
                observer_node,
                reason: RetractionReason::PeerSessionDisconnected,
                ..
            } if observer_node == "aspen1"
        )));
        assert_eq!(ds.assertions().len(), 1);

        // Stale gossip replay from disconnected aspen3 session (lease_epoch 1) MUST be rejected.
        assert!(matches!(
            ds.apply_assert(FederatedAssertion {
                origin_node: "aspen3".into(),
                facet_id: "facet-1".into(),
                lease_epoch: 1,
                lease_expires_tick: 100,
                capability_id: None,
                value: v_a,
            }),
            Err(FederatedDataspaceError::StaleLeaseEpoch {
                min_epoch: 2,
                presented_epoch: 1,
                ..
            })
        ));

        // Now expire aspen2's lease at tick 50 -> `shared` disappears and aspen1 is notified!
        let expiry_notes = ds.expire_leases(50).expect("expire leases at tick 50");
        assert_eq!(expiry_notes.len(), 1);
        assert!(matches!(
            &expiry_notes[0],
            FederatedNotification::Retracted {
                observer_node,
                origin_node,
                value,
                reason: RetractionReason::LeaseExpired,
                ..
            } if observer_node == "aspen1" && origin_node == "aspen2" && *value == shared
        ));
        assert!(ds.assertions().is_empty());
    }

    #[test]
    fn federated_dataspace_revocation_tombstones_block_stale_gossip_resurrection() {
        let mut ds = FederatedDataspaceState::new();
        ds.apply_observe(FederatedObserver {
            observer_node: "aspen1".into(),
            facet_id: "security-watch".into(),
            pattern: wildcard_pattern(),
        })
        .expect("observe");

        let cap_assertion = FederatedAssertion {
            origin_node: "aspen2".into(),
            facet_id: "delegate-1".into(),
            lease_epoch: 3,
            lease_expires_tick: 500,
            capability_id: Some("cap:vault-read-01".into()),
            value: service_val("vault-grant", "aspen2"),
        };
        ds.apply_assert(cap_assertion.clone()).expect("initial capability assert");

        // Install monotonic RevocationTombstone at epoch 5 -> atomically retracts live assertion.
        let revoke_notes = ds
            .apply_revocation(RevocationTombstone {
                subject: RevocationSubject::Capability("cap:vault-read-01".into()),
                revocation_epoch: 5,
                revoked_by_node: "aspen1".into(),
                revoked_at_tick: 20,
                reason: "key compromised".into(),
            })
            .expect("apply revocation");
        assert!(revoke_notes.iter().any(|n| matches!(n, FederatedNotification::Retracted {
            reason: RetractionReason::RevocationTombstone,
            ..
        })));
        assert!(revoke_notes.iter().any(|n| matches!(n, FederatedNotification::Revoked {
            revocation_epoch: 5,
            retracted_count: 1,
            ..
        })));
        assert!(ds.assertions().is_empty());

        // Stale tombstone downgrade (epoch 4 < 5) is strictly rejected.
        assert!(matches!(
            ds.apply_revocation(RevocationTombstone {
                subject: RevocationSubject::Capability("cap:vault-read-01".into()),
                revocation_epoch: 4,
                revoked_by_node: "aspen3".into(),
                revoked_at_tick: 15,
                reason: "stale".into(),
            }),
            Err(FederatedDataspaceError::StaleRevocationEpoch {
                current_epoch: 5,
                presented_epoch: 4,
                ..
            })
        ));

        // Stale gossip replay (at original epoch 3 AND even forged higher epoch 99) can NEVER
        // resurrect the revoked capability!
        let mut forged_replay = cap_assertion.clone();
        forged_replay.lease_epoch = 99;
        let report = ds.merge_gossip(vec![], vec![cap_assertion, forged_replay]).expect("merge gossip");
        assert_eq!(report.assertions_accepted, 0);
        assert_eq!(report.assertions_rejected.len(), 2);
        assert!(
            report
                .assertions_rejected
                .iter()
                .all(|(_, err)| matches!(err, FederatedDataspaceError::RevokedByTombstone { .. }))
        );
        assert!(ds.assertions().is_empty());
    }

    #[test]
    fn federated_dataspace_blocks_u64_max_replay_after_disconnect_and_fails_closed_on_tombstone_overflow() {
        let mut ds = FederatedDataspaceState::new();
        let max_epoch_assertion = FederatedAssertion {
            origin_node: "aspen3".into(),
            facet_id: "facet-max".into(),
            lease_epoch: u64::MAX,
            lease_expires_tick: 500,
            capability_id: None,
            value: service_val("edge-svc", "aspen3"),
        };
        ds.apply_assert(max_epoch_assertion.clone()).expect("assert at u64::MAX");
        let notes = ds.retract_peer_session("aspen3");
        assert!(notes.is_empty());
        assert_eq!(ds.peer_retracted_through_epoch("aspen3"), Some(u64::MAX));

        // B8: Replaying the u64::MAX assertion after disconnect MUST be strictly rejected!
        assert!(matches!(
            ds.apply_assert(max_epoch_assertion),
            Err(FederatedDataspaceError::StaleLeaseEpoch {
                presented_epoch: u64::MAX,
                ..
            })
        ));
        assert!(ds.assertions().is_empty());

        // B8: Fill tombstone table to MAX_REVOCATION_TOMBSTONES -> merge_gossip MUST fail closed
        // with CapacityExceeded("tombstones") and NOT admit the batch's revoked assertion!
        for idx in 0..MAX_REVOCATION_TOMBSTONES {
            ds.apply_revocation(RevocationTombstone {
                subject: RevocationSubject::Capability(format!("cap:fill-{idx}")),
                revocation_epoch: 1,
                revoked_by_node: "aspen1".into(),
                revoked_at_tick: 1,
                reason: "fill".into(),
            })
            .expect("fill tombstone");
        }

        let overflow_tombstone = RevocationTombstone {
            subject: RevocationSubject::Capability("cap:revoked-overflow".into()),
            revocation_epoch: 1,
            revoked_by_node: "aspen1".into(),
            revoked_at_tick: 2,
            reason: "compromised".into(),
        };
        let revoked_assertion = FederatedAssertion {
            origin_node: "aspen2".into(),
            facet_id: "facet-revoked".into(),
            lease_epoch: 1,
            lease_expires_tick: 500,
            capability_id: Some("cap:revoked-overflow".into()),
            value: service_val("compromised-svc", "aspen2"),
        };
        let err = ds
            .merge_gossip(vec![overflow_tombstone], vec![revoked_assertion])
            .expect_err("tombstone overflow must fail batch closed");
        assert_eq!(err, FederatedDataspaceError::CapacityExceeded("tombstones"));
        assert!(ds.assertions().is_empty(), "batch assertion must NOT be admitted on tombstone overflow");
    }
}
