//! Pure membership, failure-observation, placement, and fencing contracts.
//!
//! Membership snapshots are explicit inputs rather than ambient truth. This
//! module performs no clock, network, persistence, policy, or role effects.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
mod allocator;
mod demand;
mod fields;
mod health;
mod mirror;
mod model;
mod quorum;
mod tenure;

pub use admission::*;
pub use allocator::*;
pub use demand::*;
use fields::*;
pub use health::*;
pub use mirror::*;
pub use model::*;
pub use quorum::*;
pub use tenure::*;

mod schemas {
    pub const MEMBERSHIP_SOURCE_PROFILE_SCHEMA: &str = "molten.fabric.membership.source-profile.v1";
    pub const NODE_DESCRIPTOR_SCHEMA: &str = "molten.fabric.membership.node-descriptor.v1";
    pub const MEMBERSHIP_VIEW_SCHEMA: &str = "molten.fabric.membership.view.v1";
    pub const FAILURE_OBSERVATION_SCHEMA: &str = "molten.fabric.membership.failure-observation.v1";
    pub const PLACEMENT_PLAN_SCHEMA: &str = "molten.fabric.placement.plan.v1";
    pub const ROLE_ASSIGNMENT_SCHEMA: &str = "molten.fabric.membership.role-assignment.v1";
    pub const FENCING_PROFILE_SCHEMA: &str = "molten.fabric.membership.fencing-profile.v1";
    pub const MEMBERSHIP_EVIDENCE_SCHEMA: &str = "molten.fabric.membership.evidence.v1";
}

mod bounds {
    pub const MAX_MEMBERSHIP_ITEMS: usize = 4_096;
    pub const MAX_MEMBERSHIP_TEXT_BYTES: usize = 256;
    pub const MAX_PLACEMENT_REPLICAS: u32 = 64;
    pub const MAX_PLACEMENT_SEARCH_STEPS: u64 = 100_000;
    pub const MAX_CONFIDENCE_BASIS_POINTS: u16 = 10_000;
}
const ADJACENT_PAIR_WIDTH: usize = 2;

mod claims {
    use super::*;
    const REQUIRED_MEMBERSHIP_NON_CLAIM_COUNT: usize = 7;
    const REQUIRED_FAILURE_NON_CLAIM_COUNT: usize = 4;
    pub const REQUIRED_MEMBERSHIP_NON_CLAIMS: [MembershipNonClaim; REQUIRED_MEMBERSHIP_NON_CLAIM_COUNT] = [
        MembershipNonClaim::NoConsensus,
        MembershipNonClaim::NoGlobalTruth,
        MembershipNonClaim::NoFailureProof,
        MembershipNonClaim::NoCapabilityAuthority,
        MembershipNonClaim::NoPlacementCommit,
        MembershipNonClaim::NoConnectivityEligibility,
        MembershipNonClaim::NoServiceCorrectness,
    ];

    pub const REQUIRED_FAILURE_NON_CLAIMS: [FailureNonClaim; REQUIRED_FAILURE_NON_CLAIM_COUNT] = [
        FailureNonClaim::NoProcessDeathProof,
        FailureNonClaim::NoMembershipMutation,
        FailureNonClaim::NoAuthorityRevocation,
        FailureNonClaim::NoOwnershipTransfer,
    ];
}

#[cfg(test)]
mod tests;

pub use bounds::*;
pub use claims::*;
pub use schemas::*;
