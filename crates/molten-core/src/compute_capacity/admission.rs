//! Offer validation, observation and reservation eligibility.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn has_invalid_optional_ids(ids: [Option<&str>; 4]) -> bool {
    ids.into_iter().flatten().any(|id| !valid_id(id))
}

// r[impl molten.compute_capacity.offers]
pub fn validate_offer(offer: &Offer) -> Result<(), CapacityIssue> {
    let is_valid = offer.schema == OFFER_SCHEMA
        && [
            &offer.host_id,
            &offer.host_incarnation,
            &offer.device_incarnation,
            &offer.provider_profile_ref,
            &offer.source_profile_ref,
        ]
        .into_iter()
        .all(|id| valid_id(id))
        && offer.revision > 0
        && offer.topology_generation > 0
        && offer.expires_at > offer.observed_at
        && !offer.pools.is_empty()
        && !offer.views.is_empty()
        && offer.pools.len() <= MAX_ITEMS
        && offer.views.len() <= MAX_ITEMS
        && bounded_unique(offer.pools.iter().map(|pool| pool.id.as_str()))
        && bounded_unique(offer.views.iter().map(|view| view.id.as_str()))
        && offer.compatibility.qualification_refs.len() <= MAX_ITEMS
        && bounded_unique(offer.compatibility.qualification_refs.iter().map(String::as_str))
        && !has_invalid_optional_ids([
            offer.compatibility.backend.as_deref(),
            offer.compatibility.runtime.as_deref(),
            offer.compatibility.architecture.as_deref(),
            offer.compatibility.topology.as_deref(),
        ]);
    if !is_valid {
        return Err(CapacityIssue::InvalidInput);
    }
    for pool in &offer.pools {
        let is_within_total = pool.allocatable <= pool.total
            && pool.observed_used.is_none_or(|used| used <= pool.total)
            && pool.observed_free.is_none_or(|free| free <= pool.total)
            && !matches!((pool.observed_used, pool.observed_free), (Some(used), Some(free)) if used.checked_add(free).is_none_or(|sum| sum > pool.total));
        if !valid_id(&pool.authority_id) || !is_within_total {
            return Err(CapacityIssue::InvalidInput);
        }
    }
    for view in &offer.views {
        let is_valid_view = valid_id(&view.device_id)
            && view.partition_id.as_deref().is_none_or(valid_id)
            && !view.backing_pools.is_empty()
            && view.backing_pools.len() <= MAX_ITEMS
            && bounded_unique(view.backing_pools.iter().map(String::as_str))
            && view.backing_pools.iter().all(|id| offer.pools.iter().any(|pool| pool.id == *id));
        if !is_valid_view {
            return Err(CapacityIssue::InvalidInput);
        }
    }
    debug_assert!(!offer.pools.is_empty() && !offer.views.is_empty());
    debug_assert!(offer.expires_at > offer.observed_at);
    Ok(())
}

// r[impl molten.compute_capacity.offers]
pub fn observe(state: &CapacityState, offer: Offer) -> Result<CapacityState, CapacityIssue> {
    validate_offer(&offer)?;
    if offer.observation_charge_cursor.is_some_and(|cursor| cursor > state.charge_cursor) {
        return Err(CapacityIssue::InsufficientEvidence);
    }
    if state.offers.len() >= MAX_ITEMS && !state.offers.contains_key(&offer.host_id) {
        return Err(CapacityIssue::InvalidInput);
    }
    if state.allocations.values().any(|allocation| {
        allocation.host_id == offer.host_id
            && offer.observation_charge_cursor.is_some_and(|cursor| allocation.charge_cursor <= cursor)
            && allocation.charge_at > offer.observed_at
    }) {
        return Err(CapacityIssue::InsufficientEvidence);
    }
    if let Some(previous) = state.offers.get(&offer.host_id) {
        if offer.revision <= previous.revision || offer.observed_at < previous.observed_at {
            return Err(CapacityIssue::Stale);
        }
        // Physical pool authorities and identities cannot silently change while charged.
        for allocation in state
            .allocations
            .values()
            .filter(|a| a.host_id == offer.host_id && a.status != ReservationStatus::Released)
        {
            for claim in &allocation.claims {
                let Some(old) = previous.pools.iter().find(|pool| pool.id == claim.pool_id) else {
                    return Err(CapacityIssue::InvalidInput);
                };
                let Some(new) = offer.pools.iter().find(|pool| pool.id == claim.pool_id) else {
                    return Err(CapacityIssue::Unavailable);
                };
                if old.authority_id != new.authority_id || old.kind != new.kind {
                    return Err(CapacityIssue::Unsupported);
                }
            }
        }
    }
    let mut next = state.clone();
    next.offers.insert(offer.host_id.clone(), offer);
    debug_assert!(next.offers.len() >= state.offers.len());
    debug_assert!(next.offers.len() <= MAX_ITEMS);
    Ok(next)
}

fn compatibility_issue(actual: &Compatibility, required: &RequiredCompatibility) -> Option<CapacityIssue> {
    for pair in [
        (&required.backend, &actual.backend),
        (&required.runtime, &actual.runtime),
        (&required.architecture, &actual.architecture),
        (&required.topology, &actual.topology),
    ] {
        match pair {
            (Some(_), None) => return Some(CapacityIssue::InsufficientEvidence),
            (Some(req), Some(act)) if act != req => return Some(CapacityIssue::Incompatible),
            _ => {}
        }
    }
    actual.qualification_refs.is_empty().then_some(CapacityIssue::InsufficientEvidence)
}

#[derive(Clone, Copy)]
pub(super) struct PoolKey<'a> {
    pub(super) host_id: &'a str,
    pub(super) pool_id: &'a str,
}
struct PoolCharges {
    charged: u64,
    unobserved_charged: u64,
}
pub(super) fn charged(state: &CapacityState, key: PoolKey<'_>) -> Option<u64> {
    charged_since(state, key, None)
}
fn charged_since(state: &CapacityState, key: PoolKey<'_>, basis: Option<u64>) -> Option<u64> {
    state
        .allocations
        .values()
        .filter(|a| a.host_id == key.host_id && a.status != ReservationStatus::Released)
        .filter(|a| basis.is_none_or(|cursor| a.charge_cursor > cursor))
        .try_fold(0_u64, |sum, a| {
            a.claims
                .iter()
                .filter(|claim| claim.pool_id == key.pool_id)
                .try_fold(sum, |sum, claim| sum.checked_add(claim.quantity))
        })
}

fn available(pool: &Pool, charges: PoolCharges) -> Result<u64, CapacityIssue> {
    let observed = match (pool.observed_free, pool.observed_used) {
        (Some(free), _) => free,
        (None, Some(used)) => pool.total.checked_sub(used).ok_or(CapacityIssue::InvalidInput)?,
        (None, None) => return Err(CapacityIssue::InsufficientEvidence),
    };
    Ok(pool
        .allocatable
        .saturating_sub(charges.charged)
        .min(observed.saturating_sub(charges.unobserved_charged)))
}
// r[impl molten.compute_capacity.backing_pools]
// r[impl molten.compute_capacity.reservation_authority]
pub fn eligibility(state: &CapacityState, input: &ReservationInput) -> Eligibility {
    admit(state, input).map_or_else(Eligibility::Rejected, |()| Eligibility::Eligible)
}

/// Applies the eligibility checks in their fixed order; the first failed check names the issue.
fn admit(state: &CapacityState, input: &ReservationInput) -> Result<(), CapacityIssue> {
    let offer = state.offers.get(&input.host_id).ok_or(CapacityIssue::Unavailable)?;
    check_request_shape(offer, input)?;
    let is_fresh = input.host_incarnation == offer.host_incarnation
        && input.device_incarnation == offer.device_incarnation
        && input.offer_revision == offer.revision
        && input.topology_generation == offer.topology_generation
        && input.now >= offer.observed_at
        && input.now < offer.expires_at;
    if !is_fresh {
        return Err(CapacityIssue::Stale);
    }
    if offer.health != Health::Healthy {
        return Err(CapacityIssue::Unavailable);
    }
    let view = offer.views.iter().find(|view| view.id == input.view_id).ok_or(CapacityIssue::Unsupported)?;
    if view.granularity != input.granularity || !view.is_grouping_enforced {
        return Err(CapacityIssue::Unsupported);
    }
    if let Some(issue) = compatibility_issue(&offer.compatibility, &input.compatibility) {
        return Err(issue);
    }
    if offer.label_authority < input.minimum_label_authority {
        return Err(CapacityIssue::WeakAuthority);
    }
    check_grant(input)?;
    check_serving(state, input)?;
    check_claims(state, offer, view, input)?;
    // Every physical chip in a supported grouping must be claimed; omitting one
    // must not turn a tray/mesh into an unqualified partial grouping.
    if view.backing_pools.iter().any(|pool_id| !input.claims.iter().any(|claim| &claim.pool_id == pool_id)) {
        return Err(CapacityIssue::Unsupported);
    }
    debug_assert_eq!(offer.health, Health::Healthy);
    debug_assert_eq!(view.granularity, input.granularity);
    Ok(())
}

fn check_request_shape(offer: &Offer, input: &ReservationInput) -> Result<(), CapacityIssue> {
    let ids = [
        &input.consumer_id,
        &input.operation_id,
        &input.attempt_id,
        &input.grant_ref,
        &input.view_id,
        &input.host_incarnation,
        &input.device_incarnation,
    ];
    let has_valid_claims = validate_offer(offer).is_ok()
        && !input.claims.is_empty()
        && input.claims.len() <= MAX_ITEMS
        && bounded_unique(input.claims.iter().map(|c| c.pool_id.as_str()))
        && input.claims.iter().all(|c| c.quantity > 0);
    let has_valid_ids = ids.into_iter().all(|id| valid_id(id))
        && input.serving_allocation_id.as_deref().is_none_or(valid_id)
        && input.owner_generation > 0
        && !has_invalid_optional_ids([
            input.compatibility.backend.as_deref(),
            input.compatibility.runtime.as_deref(),
            input.compatibility.architecture.as_deref(),
            input.compatibility.topology.as_deref(),
        ]);
    if !has_valid_claims || !has_valid_ids {
        return Err(CapacityIssue::InvalidInput);
    }
    debug_assert!(!input.claims.is_empty() && input.claims.len() <= MAX_ITEMS);
    debug_assert!(input.owner_generation > 0);
    Ok(())
}

fn check_grant(input: &ReservationInput) -> Result<(), CapacityIssue> {
    if input.grant.is_revoked {
        return Err(CapacityIssue::RevokedGrant);
    }
    if !(input.grant.is_valid
        && input.grant.grant_ref == input.grant_ref
        && input.grant.consumer_id == input.consumer_id
        && input.now < input.grant.expires_at)
    {
        return Err(CapacityIssue::InvalidGrant);
    }
    Ok(())
}

fn check_serving(state: &CapacityState, input: &ReservationInput) -> Result<(), CapacityIssue> {
    if let Some(serving_id) = &input.serving_allocation_id {
        let serving = state.allocations.get(serving_id).ok_or(CapacityIssue::InsufficientEvidence)?;
        if input.kind != AllocationKind::Execution
            || serving.kind != AllocationKind::ServingDeployment
            || serving.status == ReservationStatus::Released
        {
            return Err(CapacityIssue::InsufficientEvidence);
        }
    }
    Ok(())
}

fn check_claims(
    state: &CapacityState,
    offer: &Offer,
    view: &View,
    input: &ReservationInput,
) -> Result<(), CapacityIssue> {
    for claim in &input.claims {
        if !view.backing_pools.contains(&claim.pool_id) {
            return Err(CapacityIssue::Unsupported);
        }
        let pool = offer.pools.iter().find(|pool| pool.id == claim.pool_id).ok_or(CapacityIssue::Unsupported)?;
        let key = PoolKey {
            host_id: &input.host_id,
            pool_id: &claim.pool_id,
        };
        let basis = pool.is_observation_debited.then_some(offer.observation_charge_cursor).flatten();
        let charges = PoolCharges {
            charged: charged(state, key).ok_or(CapacityIssue::InsufficientEvidence)?,
            unobserved_charged: charged_since(state, key, basis).ok_or(CapacityIssue::InsufficientEvidence)?,
        };
        if available(pool, charges)? < claim.quantity {
            return Err(CapacityIssue::InsufficientCapacity);
        }
    }
    debug_assert!(!input.claims.is_empty());
    debug_assert!(input.claims.iter().all(|c| view.backing_pools.contains(&c.pool_id)));
    Ok(())
}
