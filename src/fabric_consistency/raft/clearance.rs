//! The live Raft production-admission decision this shell evaluates, and the check every
//! nonproduction consumer runs against a plan's or a proof's decision receipt.
//!
//! The shell has no source of environment policies or operator approvals: it asks the pure
//! decision about the registered `live-raft-static-v1` descriptor with neither, so the decision
//! denies. Loading an operator-declared policy and an authenticated approval is the remaining
//! operator input of `admit-live-raft-production-cohort`.

use molten_coordination_core::registry as kernel;

/// The production-admission decision for the registered live Raft engine. It denies today: no
/// environment policy or operator approval reaches it.
// r[impl molten.fabric_consistency.production_admission_consumers]
pub fn production_admission_decision() -> crate::error::Result<kernel::ConsensusEngineProductionAdmissionDecision> {
    let registry = kernel::default_consensus_engine_registry().map_err(crate::error::Failure::from_kernel)?;
    let descriptor = registry
        .entries
        .iter()
        .find(|entry| {
            entry.profile_id == super::LIVE_RAFT_ALGORITHM_PROFILE
                && entry.implementation_id == super::LIVE_RAFT_IMPLEMENTATION_PROFILE
        })
        .ok_or_else(|| crate::error::Failure::invalid_harness("live Raft engine is not registered"))?;
    kernel::decide_consensus_engine_production_admission(&kernel::ConsensusEngineProductionAdmissionInput {
        descriptor,
        environment: kernel::CONSENSUS_ENVIRONMENT_PRODUCTION,
        policy: None,
        approval: None,
        evaluated_at: None,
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
