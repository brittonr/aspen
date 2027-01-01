//! The live Raft production-admission decision this shell evaluates, and the checks consumers run
//! against a plan's or a proof's decision receipt.
//!
//! Without a production-admission source the shell asks the pure decision about the registered
//! `live-raft-static-v1` descriptor with no policy, so the decision denies and every consumer
//! accepts only that bound denial. A service whose operator selected a declared environment loads
//! a verified source ([`super::source`]) and decides once per start for that environment on its
//! own startup source binding. When the policy names that binding it pins the receipt, and
//! production consumers then also accept exactly that pinned, re-verified receipt; when it names
//! another binding the service keeps the bound denial. The pin binds only a plan of the declared
//! three static voters; a five-voter plan accepts only its own denial.

/// A verified source's policy, decided for its declared environment on the deciding node's own
/// startup source binding.
pub struct ProductionAdmissionInputs<'a> {
    pub environment: &'a str,
    pub policy: &'a molten_coordination_core::roster::ConsensusEngineProductionPolicy,
    /// The ref of the startup source binding this node admitted at start.
    pub source_binding_ref: &'a str,
}

/// The registered live Raft engine descriptor every production-admission decision is made
/// against. `molten reliability production-policy-export` prints its `descriptor_ref` beside the
/// exported policy's ref.
pub fn live_descriptor() -> crate::failures::Result<molten_coordination_core::roster::ConsensusEngineDescriptor> {
    let registry = molten_coordination_core::roster::default_consensus_engine_registry()
        .map_err(crate::failures::Failure::from_kernel)?;
    registry
        .entries
        .into_iter()
        .find(|entry| {
            entry.profile_id == super::LIVE_RAFT_ALGORITHM_PROFILE
                && entry.implementation_id == super::LIVE_RAFT_IMPLEMENTATION_PROFILE
        })
        .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft engine is not registered"))
}

/// The production-admission decision for the registered live Raft engine with no source. It
/// denies: no environment policy reaches it.
// r[impl molten.fabric_consistency.production_admission_consumers]
pub fn production_admission_decision()
-> crate::failures::Result<molten_coordination_core::roster::ConsensusEngineProductionAdmissionDecision> {
    let descriptor = live_descriptor()?;
    molten_coordination_core::roster::decide_consensus_engine_production_admission(
        &molten_coordination_core::roster::ConsensusEngineProductionAdmissionInput {
            descriptor: &descriptor,
            environment: molten_coordination_core::roster::CONSENSUS_ENVIRONMENT_PRODUCTION,
            policy: None,
            source_binding_ref: None,
        },
    )
    .map_err(crate::failures::Failure::from_kernel)
}

/// The decision for a verified source's declared environment, never the reserved `production`
/// scope, on the deciding node's startup source binding.
// r[impl molten.fabric_consistency.production_admission_decision]
pub fn production_admission_decision_in(
    inputs: ProductionAdmissionInputs<'_>,
) -> crate::failures::Result<molten_coordination_core::roster::ConsensusEngineProductionAdmissionDecision> {
    let descriptor = live_descriptor()?;
    molten_coordination_core::roster::decide_consensus_engine_production_admission(
        &molten_coordination_core::roster::ConsensusEngineProductionAdmissionInput {
            descriptor: &descriptor,
            environment: inputs.environment,
            policy: Some(inputs.policy),
            source_binding_ref: Some(inputs.source_binding_ref),
        },
    )
    .map_err(crate::failures::Failure::from_kernel)
}

/// Whether a claim or replica asserts production admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ProductionClaim {
    Denied,
    Admitted,
}

impl ProductionClaim {
    pub const fn is_admitted(self) -> bool {
        matches!(self, Self::Admitted)
    }
}

impl From<bool> for ProductionClaim {
    fn from(is_admitted: bool) -> Self {
        if is_admitted { Self::Admitted } else { Self::Denied }
    }
}

/// Whether `claim` and `decision_ref` are exactly the denial [`production_admission_decision`]
/// returns. A nonproduction surface accepts nothing else: neither an admitted claim nor a claim
/// bound to another decision receipt.
// r[impl molten.fabric_consistency.production_admission_consumers]
pub fn is_production_denial(claim: ProductionClaim, decision_ref: &str) -> crate::failures::Result<bool> {
    let decision = production_admission_decision()?;
    Ok(!claim.is_admitted() && !decision.is_admitted() && decision.receipt_ref == decision_ref)
}

/// [`is_production_denial`] for a start plan's production fields, against the decision of the
/// plan's own static voter count ([`super::production_admission_decision_for`]).
pub fn is_plan_production_denial(plan: &super::ReplicaStartPlan) -> crate::failures::Result<bool> {
    let decision = super::production_admission_decision_for(super::plan_voter_count(plan)?)?;
    Ok(!plan.production_admitted && !decision.is_admitted() && decision.receipt_ref == plan.production_admission_ref)
}

/// Whether a production consumer accepts a claim: the bound denial, or exactly the admission
/// `pinned` holds for its declared environment after re-verifying it.
// r[impl molten.fabric_consistency.production_admission_consumers]
pub fn is_production_accepted(
    claim: ProductionClaim,
    decision_ref: &str,
    pinned: Option<&super::source::PinnedProductionAdmission>,
) -> crate::failures::Result<bool> {
    if is_production_denial(claim, decision_ref)? {
        return Ok(true);
    }
    pinned.map_or(Ok(false), |pinned| pinned.admits(claim, decision_ref))
}

/// [`is_production_accepted`] for a start plan's production fields: the denial of the plan's own
/// static voter count, or the pinned admission, which binds only a three-voter plan.
// r[impl molten.fabric_consistency.production_admission_consumers]
pub fn is_plan_production_accepted(
    plan: &super::ReplicaStartPlan,
    pinned: Option<&super::source::PinnedProductionAdmission>,
) -> crate::failures::Result<bool> {
    if is_plan_production_denial(plan)? {
        return Ok(true);
    }
    if super::plan_voter_count(plan)? != super::StaticVoterCount::Three {
        return Ok(false);
    }
    pinned.map_or(Ok(false), |pinned| {
        pinned.admits(ProductionClaim::from(plan.production_admitted), &plan.production_admission_ref)
    })
}
