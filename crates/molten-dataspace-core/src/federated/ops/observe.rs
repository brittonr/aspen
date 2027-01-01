//! Authorized assertion/observer admission and tombstone checks for
//! [`super::machine::FederatedDataspaceState`].

use alloc::borrow::ToOwned;
use alloc::collections::*;

use super::faults::*;
use super::filter::*;
use super::machine::*;
use super::*;

pub(super) fn admit_authorized_assertion(
    state: &mut FederatedDataspaceState,
    grant: &FederatedNamespaceGrant,
    assertion: FederatedAssertion,
) -> Result<alloc::vec::Vec<FederatedNotification>, FederatedDataspaceError> {
    admit_assertion_against_grant(grant, &assertion, state.logical_tick)?;
    state.apply_assert(assertion)
}

/// Capability-checked observe registration: validates pattern bounds & namespace grant
/// fail-closed before mutating state.
pub(super) fn admit_authorized_subscription(
    state: &mut FederatedDataspaceState,
    grant: &FederatedNamespaceGrant,
    observer: FederatedObserver,
) -> Result<alloc::vec::Vec<FederatedNotification>, FederatedDataspaceError> {
    let max_pattern_bytes = super::filter::usize_to_u64(state.interest_policy.max_pattern_bytes);
    let parsed = validate_interest_pattern(&observer.pattern, max_pattern_bytes)?;
    admit_observer_against_grant(grant, &observer, &parsed, state.logical_tick)?;
    register_subscription(state, observer)
}

/// Register a peer observer and immediately emit `Asserted` notifications for every currently
/// visible matching assertion (deduplicated per value, deterministic order).
pub(super) fn register_subscription(
    state: &mut FederatedDataspaceState,
    observer: FederatedObserver,
) -> Result<alloc::vec::Vec<FederatedNotification>, FederatedDataspaceError> {
    check_token("observer_node", &observer.observer_node)?;
    check_token("facet_id", &observer.facet_id)?;
    let max_pattern_bytes = super::filter::usize_to_u64(state.interest_policy.max_pattern_bytes);
    validate_interest_pattern(&observer.pattern, max_pattern_bytes)?;
    let is_new_observer = !state.observers.contains(&observer);
    if is_new_observer && state.observers.len() >= MAX_FEDERATED_OBSERVERS {
        return Err(FederatedDataspaceError::CapacityExceeded("observers"));
    }
    if is_new_observer {
        let peer_subs = state.observers.iter().filter(|obs| obs.observer_node == observer.observer_node).count();
        if peer_subs >= state.interest_policy.max_subscriptions_per_peer {
            return Err(FederatedDataspaceError::CapacityExceeded("peer-observers"));
        }
    }
    let mut notifications = alloc::vec::Vec::with_capacity(state.assertions.len().min(MAX_FEDERATED_ASSERTIONS));
    let mut seen_values = BTreeSet::new();
    for assertion in state.assertions.values() {
        if crate::dataspace::staging::observe_value_matches(&observer.pattern, &assertion.value)
            && seen_values.insert(assertion.value.value_ref().to_owned())
        {
            if notifications.len() >= MAX_FEDERATED_ASSERTIONS {
                return Err(FederatedDataspaceError::CapacityExceeded("observer-notifications"));
            }
            notifications.push(FederatedNotification::Asserted {
                observer_node: observer.observer_node.clone(),
                observer_facet: observer.facet_id.clone(),
                origin_node: assertion.origin_node.clone(),
                origin_facet: assertion.facet_id.clone(),
                value: assertion.value.clone(),
            });
        }
    }
    state.observers.insert(observer);
    Ok(notifications)
}

pub(super) fn check_tombstones(
    state: &FederatedDataspaceState,
    assertion: &FederatedAssertion,
) -> Result<(), FederatedDataspaceError> {
    let value_subject = RevocationSubject::ValueRef(assertion.value.value_ref().to_owned());
    if let Some(tombstone) = state.tombstones.get(&value_subject)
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
        if let Some(tombstone) = state.tombstones.get(&cap_subject)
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
    if let Some(tombstone) = state.tombstones.get(&facet_subject)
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
