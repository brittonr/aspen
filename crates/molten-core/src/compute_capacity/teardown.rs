//! Activation, uncertainty and release transitions for reserved allocations.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LifecycleEvent {
    Drain,
    Cancel,
    Timeout,
    LostStopAcknowledgement,
    BackendDisappeared,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerInput {
    pub allocation_id: String,
    pub consumer_id: String,
    pub owner_generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleOutcome {
    pub state: CapacityState,
    pub effects: Vec<EffectIntent>,
    pub issue: Option<CapacityIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivationEvidence {
    pub allocation_id: String,
    pub owner_generation: u64,
    pub backend_ref: String,
    pub is_active: bool,
    pub enforcement: EnforcementStrength,
}

// r[impl molten.compute_capacity.reservation_authority]
pub fn acknowledge_activation(
    state: &CapacityState,
    owner: &OwnerInput,
    evidence: &ActivationEvidence,
) -> LifecycleOutcome {
    let Some(existing) = state.allocations.get(&owner.allocation_id) else {
        return LifecycleOutcome {
            state: state.clone(),
            effects: vec![],
            issue: Some(CapacityIssue::WrongOwner),
        };
    };
    if existing.consumer_id != owner.consumer_id || existing.owner_generation != owner.owner_generation {
        return LifecycleOutcome {
            state: state.clone(),
            effects: vec![],
            issue: Some(CapacityIssue::WrongOwner),
        };
    }
    if existing.status == ReservationStatus::Active {
        let is_active_matched = evidence.allocation_id == existing.id
            && evidence.owner_generation == existing.owner_generation
            && evidence.is_active
            && evidence.enforcement == existing.enforcement
            && existing.activation_backend_ref.as_deref() == Some(evidence.backend_ref.as_str());
        return LifecycleOutcome {
            state: state.clone(),
            effects: vec![],
            issue: if is_active_matched {
                None
            } else {
                Some(CapacityIssue::InsufficientEvidence)
            },
        };
    }
    let has_valid_activation = existing.status == ReservationStatus::Intent
        && evidence.allocation_id == existing.id
        && evidence.owner_generation == owner.owner_generation
        && valid_id(&evidence.backend_ref)
        && evidence.is_active
        && evidence.enforcement != EnforcementStrength::LogicalFenceOnly;
    if !has_valid_activation {
        return LifecycleOutcome {
            state: state.clone(),
            effects: vec![],
            issue: Some(CapacityIssue::InsufficientEvidence),
        };
    }
    let mut allocation = existing.clone();
    allocation.status = ReservationStatus::Active;
    allocation.enforcement = evidence.enforcement;
    allocation.activation_backend_ref = Some(evidence.backend_ref.clone());
    let mut next = state.clone();
    next.allocations.insert(owner.allocation_id.clone(), allocation);
    debug_assert_eq!(next.allocations[&owner.allocation_id].status, ReservationStatus::Active);
    debug_assert_eq!(next.allocations.len(), state.allocations.len());
    LifecycleOutcome {
        state: next,
        effects: vec![],
        issue: None,
    }
}

fn retired_owner_outcome(state: &CapacityState, owner: &OwnerInput) -> LifecycleOutcome {
    let is_owner = state.retired_allocations.iter().any(|allocation| {
        allocation.id == owner.allocation_id
            && allocation.consumer_id == owner.consumer_id
            && allocation.owner_generation == owner.owner_generation
    });
    LifecycleOutcome {
        state: state.clone(),
        effects: vec![],
        issue: if is_owner {
            None
        } else {
            Some(CapacityIssue::WrongOwner)
        },
    }
}

/// Moves the live `existing` record for `owner` into the bounded FIFO of released records.
fn retire(
    state: &CapacityState,
    existing: &Allocation,
    owner: &OwnerInput,
    enforcement: EnforcementStrength,
) -> LifecycleOutcome {
    let mut next = state.clone();
    next.allocations.remove(&owner.allocation_id);
    let mut allocation = existing.clone();
    allocation.status = ReservationStatus::Released;
    allocation.enforcement = enforcement;
    if next.retired_allocations.len() == MAX_ITEMS {
        next.retired_allocations.pop_front();
    }
    next.retired_allocations.push_back(allocation);
    LifecycleOutcome {
        state: next,
        effects: vec![EffectIntent::PersistRelease(owner.allocation_id.clone())],
        issue: None,
    }
}

// r[impl molten.compute_capacity.uncertainty_release]
pub fn lifecycle(state: &CapacityState, owner: &OwnerInput, event: LifecycleEvent) -> LifecycleOutcome {
    let Some(existing) = state.allocations.get(&owner.allocation_id) else {
        return retired_owner_outcome(state, owner);
    };
    if existing.consumer_id != owner.consumer_id || existing.owner_generation != owner.owner_generation {
        return LifecycleOutcome {
            state: state.clone(),
            effects: vec![],
            issue: Some(CapacityIssue::WrongOwner),
        };
    }
    let mut allocation = existing.clone();
    allocation.status = ReservationStatus::Quarantined;
    let effects = match event {
        LifecycleEvent::Drain | LifecycleEvent::Cancel => {
            vec![EffectIntent::RequestBackendRelease(owner.allocation_id.clone())]
        }
        LifecycleEvent::Timeout | LifecycleEvent::LostStopAcknowledgement | LifecycleEvent::BackendDisappeared => {
            vec![EffectIntent::Reconcile(owner.allocation_id.clone())]
        }
    };
    let mut next = state.clone();
    next.allocations.insert(owner.allocation_id.clone(), allocation);
    debug_assert_eq!(next.allocations[&owner.allocation_id].status, ReservationStatus::Quarantined);
    debug_assert!(!effects.is_empty());
    LifecycleOutcome {
        state: next,
        effects,
        issue: None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInput {
    pub owner: OwnerInput,
    pub backend_evidence: Option<BackendReleaseEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendReleaseEvidence {
    pub allocation_id: String,
    pub owner_generation: u64,
    pub backend_ref: String,
    pub is_released: bool,
    pub enforcement: EnforcementStrength,
}

// r[impl molten.compute_capacity.uncertainty_release]
pub fn release(state: &CapacityState, input: &ReleaseInput) -> LifecycleOutcome {
    let owner = &input.owner;
    let Some(existing) = state.allocations.get(&owner.allocation_id) else {
        return retired_owner_outcome(state, owner);
    };
    if existing.consumer_id != owner.consumer_id || existing.owner_generation != owner.owner_generation {
        return LifecycleOutcome {
            state: state.clone(),
            effects: vec![],
            issue: Some(CapacityIssue::WrongOwner),
        };
    }
    let Some(evidence) = &input.backend_evidence else {
        return LifecycleOutcome {
            state: state.clone(),
            effects: vec![],
            issue: Some(CapacityIssue::UncertainRelease),
        };
    };
    let has_valid_release = evidence.allocation_id == existing.id
        && evidence.owner_generation == existing.owner_generation
        && valid_id(&evidence.backend_ref)
        && evidence.is_released
        && evidence.enforcement != EnforcementStrength::LogicalFenceOnly;
    if !has_valid_release {
        return LifecycleOutcome {
            state: state.clone(),
            effects: vec![],
            issue: Some(CapacityIssue::UncertainRelease),
        };
    }
    // Serving allocations cannot be freed while live execution allocations reference them.
    if existing.kind == AllocationKind::ServingDeployment
        && state.allocations.values().any(|a| {
            a.serving_allocation_id.as_deref() == Some(&existing.id) && a.status != ReservationStatus::Released
        })
    {
        return LifecycleOutcome {
            state: state.clone(),
            effects: vec![],
            issue: Some(CapacityIssue::UncertainRelease),
        };
    }
    debug_assert!(evidence.is_released);
    debug_assert_eq!(existing.consumer_id, owner.consumer_id);
    retire(state, existing, owner, evidence.enforcement)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum NoEffectProof {
    Unproven,
    ExplicitNoEffect,
}

/// A definitive backend refusal before any effect frees an intent without fabricating release
/// evidence.
// r[impl molten.compute_capacity.uncertainty_release]
pub fn abort_unstarted_intent(state: &CapacityState, owner: &OwnerInput, proof: NoEffectProof) -> LifecycleOutcome {
    let Some(existing) = state.allocations.get(&owner.allocation_id) else {
        return retired_owner_outcome(state, owner);
    };
    if existing.consumer_id != owner.consumer_id || existing.owner_generation != owner.owner_generation {
        return LifecycleOutcome {
            state: state.clone(),
            effects: vec![],
            issue: Some(CapacityIssue::WrongOwner),
        };
    }
    let has_explicit_no_effect = match proof {
        NoEffectProof::Unproven => false,
        NoEffectProof::ExplicitNoEffect => true,
    };
    if !has_explicit_no_effect
        || existing.status != ReservationStatus::Intent
        || (existing.kind == AllocationKind::ServingDeployment
            && state.allocations.values().any(|a| a.serving_allocation_id.as_deref() == Some(&existing.id)))
    {
        return LifecycleOutcome {
            state: state.clone(),
            effects: vec![],
            issue: Some(CapacityIssue::UncertainRelease),
        };
    }
    debug_assert_eq!(existing.status, ReservationStatus::Intent);
    debug_assert_eq!(proof, NoEffectProof::ExplicitNoEffect);
    retire(state, existing, owner, EnforcementStrength::LogicalFenceOnly)
}
