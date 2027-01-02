//! Idempotent reservation of eligible claims.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.compute_capacity.reservation_authority]
pub fn reserve(state: &CapacityState, input: &ReservationInput) -> TransitionOutcome {
    if let Some(allocation) = state.allocations.values().find(|a| a.operation_id == input.operation_id) {
        return unchanged(state, replay_decision(allocation, input));
    }
    let (charge_cursor, allocation) = match charge(state, input) {
        Ok(admitted) => admitted,
        Err(issue) => return unchanged(state, ReservationOutcome::Rejected(issue)),
    };
    let id = allocation.id.clone();
    let mut next = state.clone();
    next.charge_cursor = charge_cursor;
    next.allocations.insert(id.clone(), allocation.clone());
    debug_assert!(next.charge_cursor > state.charge_cursor);
    debug_assert!(next.allocations.contains_key(&id));
    TransitionOutcome {
        state: next,
        decision: ReservationOutcome::Reserved {
            allocation,
            effects: vec![EffectIntent::PersistReservation(id.clone()), EffectIntent::Activate(id)],
        },
    }
}

fn unchanged(state: &CapacityState, decision: ReservationOutcome) -> TransitionOutcome {
    TransitionOutcome {
        state: state.clone(),
        decision,
    }
}

/// A repeated operation ID replays its live allocation only for the same owner and request.
fn replay_decision(allocation: &Allocation, input: &ReservationInput) -> ReservationOutcome {
    debug_assert_eq!(allocation.operation_id, input.operation_id);
    let is_same_owner = allocation.consumer_id == input.consumer_id
        && allocation.attempt_id == input.attempt_id
        && allocation.owner_generation == input.owner_generation
        && allocation.status != ReservationStatus::Released;
    let is_same_offer = allocation.host_id == input.host_id
        && allocation.host_incarnation == input.host_incarnation
        && allocation.device_incarnation == input.device_incarnation
        && allocation.offer_revision == input.offer_revision
        && allocation.topology_generation == input.topology_generation;
    let is_same_claim = allocation.view_id == input.view_id
        && allocation.granularity == input.granularity
        && allocation.grant_ref == input.grant_ref
        && allocation.claims == input.claims
        && allocation.kind == input.kind
        && allocation.serving_allocation_id == input.serving_allocation_id;
    let outcome = if is_same_owner && is_same_offer && is_same_claim {
        ReservationOutcome::Existing {
            allocation: allocation.clone(),
        }
    } else {
        ReservationOutcome::Rejected(CapacityIssue::WrongOwner)
    };
    debug_assert_eq!(
        matches!(outcome, ReservationOutcome::Existing { .. }),
        is_same_owner && is_same_offer && is_same_claim
    );
    outcome
}

/// Admits a fresh operation and builds its intent allocation under the next charge cursor.
fn charge(state: &CapacityState, input: &ReservationInput) -> Result<(u64, Allocation), CapacityIssue> {
    if state.retired_allocations.iter().any(|a| a.operation_id == input.operation_id) {
        return Err(CapacityIssue::WrongOwner);
    }
    if let Eligibility::Rejected(issue) = eligibility(state, input) {
        return Err(issue);
    }
    if state.allocations.len() >= MAX_ITEMS {
        return Err(CapacityIssue::InvalidInput);
    }
    let charge_cursor = state.charge_cursor.checked_add(1).ok_or(CapacityIssue::InvalidInput)?;
    // Eligibility has already resolved the offer and every claimed pool.
    let offer = state.offers.get(&input.host_id).ok_or(CapacityIssue::Unavailable)?;
    let authority_ids = input
        .claims
        .iter()
        .map(|claim| offer.pools.iter().find(|pool| pool.id == claim.pool_id).map(|pool| pool.authority_id.clone()))
        .collect::<Option<Vec<_>>>()
        .ok_or(CapacityIssue::Unsupported)?;
    let id = input.operation_id.clone();
    let allocation = Allocation {
        schema: RESERVATION_SCHEMA.into(),
        id: id.clone(),
        host_id: input.host_id.clone(),
        host_incarnation: input.host_incarnation.clone(),
        device_incarnation: input.device_incarnation.clone(),
        offer_revision: input.offer_revision,
        topology_generation: input.topology_generation,
        charge_cursor,
        charge_at: input.now,
        valid_until: input.grant.expires_at.min(offer.expires_at),
        authority_ids,
        view_id: input.view_id.clone(),
        granularity: input.granularity,
        consumer_id: input.consumer_id.clone(),
        operation_id: id,
        attempt_id: input.attempt_id.clone(),
        owner_generation: input.owner_generation,
        grant_ref: input.grant_ref.clone(),
        claims: input.claims.clone(),
        serving_allocation_id: input.serving_allocation_id.clone(),
        kind: input.kind,
        status: ReservationStatus::Intent,
        enforcement: EnforcementStrength::LogicalFenceOnly,
        activation_backend_ref: None,
    };
    debug_assert_eq!(allocation.authority_ids.len(), input.claims.len());
    debug_assert!(charge_cursor > state.charge_cursor);
    Ok((charge_cursor, allocation))
}
