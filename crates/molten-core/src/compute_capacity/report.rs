//! Bounded per-host readback of offers and their charged allocations.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapacityReadback {
    pub host_id: String,
    pub revision: u64,
    pub is_fresh: bool,
    pub health: Health,
    pub qualification_refs: Vec<String>,
    pub allocations: Vec<AllocationReadback>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationReadback {
    pub id: String,
    pub consumer_id: String,
    pub owner_generation: u64,
    pub granularity: Granularity,
    pub status: ReservationStatus,
    pub is_logically_fenced: bool,
    pub enforcement: EnforcementStrength,
}

// r[impl molten.compute_capacity.readback]
pub fn inspect(state: &CapacityState, host_id: &str, now: u64) -> Option<CapacityReadback> {
    if !valid_id(host_id) || state.allocations.len() > MAX_ITEMS {
        return None;
    }
    let offer = state.offers.get(host_id)?;
    let readback = CapacityReadback {
        host_id: host_id.into(),
        revision: offer.revision,
        is_fresh: now >= offer.observed_at && now < offer.expires_at,
        health: offer.health,
        qualification_refs: offer.compatibility.qualification_refs.clone(),
        allocations: state
            .allocations
            .values()
            .filter(|a| a.host_id == host_id)
            .map(|a| AllocationReadback {
                id: a.id.clone(),
                consumer_id: a.consumer_id.clone(),
                owner_generation: a.owner_generation,
                granularity: a.granularity,
                status: a.status,
                is_logically_fenced: a.status != ReservationStatus::Released,
                enforcement: a.enforcement,
            })
            .collect(),
    };
    debug_assert_eq!(readback.host_id, host_id);
    debug_assert!(readback.allocations.len() <= MAX_ITEMS);
    Some(readback)
}
