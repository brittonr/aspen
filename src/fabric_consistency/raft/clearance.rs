//! The live Raft production-admission decision this shell evaluates, and the checks consumers run
//! against a plan's or a proof's decision receipt.
//!
//! Without a production-admission source the shell asks the pure decision about the registered
//! `live-raft-static-v1` descriptor with neither policy nor approval, so the decision denies and
//! every consumer accepts only that bound denial. A service whose operator selected a declared
//! environment loads a verified source ([`super::source`]), decides once for that environment
//! with an admitted clock, and pins the receipt; production consumers then also accept exactly
//! that pinned, re-verified receipt. The pin binds only a plan of the declared three static
//! voters; a five-voter plan accepts only its own denial.

use molten_coordination_core::registry as kernel;

/// A verified source's policy and approval, decided for its declared environment.
pub struct ProductionAdmissionInputs<'a> {
    pub environment: &'a str,
    pub policy: &'a kernel::ConsensusEngineProductionPolicy,
    pub approval: &'a kernel::ConsensusEngineOperatorApproval,
    /// Unix seconds.
    pub evaluated_at: u64,
}

/// The registered live Raft engine descriptor every production-admission decision is made
/// against. An operator approval names its `descriptor_ref`, which `molten reliability
/// production-policy-export` prints.
pub fn live_descriptor() -> crate::error::Result<kernel::ConsensusEngineDescriptor> {
    let registry = kernel::default_consensus_engine_registry().map_err(crate::error::Failure::from_kernel)?;
    registry
        .entries
        .into_iter()
        .find(|entry| {
            entry.profile_id == super::LIVE_RAFT_ALGORITHM_PROFILE
                && entry.implementation_id == super::LIVE_RAFT_IMPLEMENTATION_PROFILE
        })
        .ok_or_else(|| crate::error::Failure::invalid_harness("live Raft engine is not registered"))
}

/// The production-admission decision for the registered live Raft engine with no source. It
/// denies: no environment policy or operator approval reaches it.
// r[impl molten.fabric_consistency.production_admission_consumers]
pub fn production_admission_decision() -> crate::error::Result<kernel::ConsensusEngineProductionAdmissionDecision> {
    let descriptor = live_descriptor()?;
    kernel::decide_consensus_engine_production_admission(&kernel::ConsensusEngineProductionAdmissionInput {
        descriptor: &descriptor,
        environment: kernel::CONSENSUS_ENVIRONMENT_PRODUCTION,
        policy: None,
        approval: None,
        evaluated_at: None,
    })
    .map_err(crate::error::Failure::from_kernel)
}

/// The decision for a verified source's declared environment, never the reserved `production`
/// scope.
// r[impl molten.fabric_consistency.production_admission_decision]
pub fn production_admission_decision_in(
    inputs: ProductionAdmissionInputs<'_>,
) -> crate::error::Result<kernel::ConsensusEngineProductionAdmissionDecision> {
    let descriptor = live_descriptor()?;
    kernel::decide_consensus_engine_production_admission(&kernel::ConsensusEngineProductionAdmissionInput {
        descriptor: &descriptor,
        environment: inputs.environment,
        policy: Some(inputs.policy),
        approval: Some(inputs.approval),
        evaluated_at: Some(inputs.evaluated_at),
    })
    .map_err(crate::error::Failure::from_kernel)
}

/// Whether `admitted` and `decision_ref` are exactly the denial [`production_admission_decision`]
/// returns. A nonproduction surface accepts nothing else: neither an admitted claim nor a claim
/// bound to another decision receipt.
// r[impl molten.fabric_consistency.production_admission_consumers]
pub fn is_production_denial(admitted: bool, decision_ref: &str) -> crate::error::Result<bool> {
    let decision = production_admission_decision()?;
    Ok(!admitted && !decision.is_admitted() && decision.receipt_ref == decision_ref)
}

/// [`is_production_denial`] for a start plan's production fields, against the decision of the
/// plan's own static voter count ([`super::production_admission_decision_for`]).
pub fn is_plan_production_denial(plan: &super::ReplicaStartPlan) -> crate::error::Result<bool> {
    let decision = super::production_admission_decision_for(super::plan_voter_count(plan)?)?;
    Ok(!plan.production_admitted && !decision.is_admitted() && decision.receipt_ref == plan.production_admission_ref)
}

/// Whether a production consumer accepts a claim: the bound denial, or exactly the admission
/// `pinned` holds for its declared environment after re-verifying it.
// r[impl molten.fabric_consistency.production_admission_consumers]
pub fn is_production_accepted(
    admitted: bool,
    decision_ref: &str,
    pinned: Option<&super::source::PinnedProductionAdmission>,
) -> crate::error::Result<bool> {
    if is_production_denial(admitted, decision_ref)? {
        return Ok(true);
    }
    pinned.map_or(Ok(false), |pinned| pinned.admits(admitted, decision_ref))
}

/// [`is_production_accepted`] for a start plan's production fields: the denial of the plan's own
/// static voter count, or the pinned admission, which binds only a three-voter plan.
// r[impl molten.fabric_consistency.production_admission_consumers]
pub fn is_plan_production_accepted(
    plan: &super::ReplicaStartPlan,
    pinned: Option<&super::source::PinnedProductionAdmission>,
) -> crate::error::Result<bool> {
    if is_plan_production_denial(plan)? {
        return Ok(true);
    }
    if super::plan_voter_count(plan)? != super::StaticVoterCount::Three {
        return Ok(false);
    }
    pinned.map_or(Ok(false), |pinned| pinned.admits(plan.production_admitted, &plan.production_admission_ref))
}
