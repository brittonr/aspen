//! The static voter count each live Raft implementation profile binds, and the production
//! decision a start plan of that count carries.
//!
//! `live-raft-static-v1` binds three voters and keeps its registered descriptor and decision
//! receipt unchanged. `live-raft-static-5-v1` binds five; its descriptor is its own, outside the
//! default engine registry, and its decision receives no policy or approval, so it denies.

/// The implementation profile of the five-voter live Raft engine.
pub const LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_PROFILE: &str =
    molten_coordination_core::roster::LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_ID;

/// The static voter count an engine implementation profile binds; any other profile has none.
// r[impl molten.consensus.live_raft_static_voter_counts]
pub fn implementation_voter_count(implementation_profile: &str) -> Option<super::StaticVoterCount> {
    match implementation_profile {
        super::LIVE_RAFT_IMPLEMENTATION_PROFILE => Some(super::StaticVoterCount::Three),
        LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_PROFILE => Some(super::StaticVoterCount::Five),
        _ => None,
    }
}

/// The live Raft implementation profile that binds `voters` static voters.
pub const fn voter_count_implementation_profile(voters: super::StaticVoterCount) -> &'static str {
    match voters {
        super::StaticVoterCount::Three => super::LIVE_RAFT_IMPLEMENTATION_PROFILE,
        super::StaticVoterCount::Five => LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_PROFILE,
    }
}

/// The production-admission decision for the engine of `voters` static voters: the registered
/// three-voter decision unchanged, or the five-voter descriptor's decision, which has no
/// environment policy and denies.
// r[impl molten.fabric_consistency.production_admission_consumers]
pub fn production_admission_decision_for(
    voters: super::StaticVoterCount,
) -> crate::failures::Result<molten_coordination_core::roster::ConsensusEngineProductionAdmissionDecision> {
    match voters {
        super::StaticVoterCount::Three => super::production_admission_decision(),
        super::StaticVoterCount::Five => {
            let descriptor = molten_coordination_core::roster::live_raft_five_voter_engine_descriptor()
                .map_err(crate::failures::Failure::from_kernel)?;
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
    }
}

/// The static voter count of an admitted start plan's membership.
pub fn plan_voter_count(plan: &super::ReplicaStartPlan) -> crate::failures::Result<super::StaticVoterCount> {
    plan.state.membership.voter_count().ok_or_else(|| {
        crate::failures::Failure::invalid_harness("live Raft plan membership holds no admitted static voter count")
    })
}

/// The admitted static voter count of a set of `members` voters; any other size has none.
pub(crate) fn admitted_voter_count(members: usize) -> Option<super::StaticVoterCount> {
    u32::try_from(members).ok().and_then(super::StaticVoterCount::from_voters)
}

/// The strict-majority quorum of `members` voters.
pub(crate) const fn majority_of(members: usize) -> usize {
    (members / 2).saturating_add(1)
}
