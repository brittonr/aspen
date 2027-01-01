#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteWorldHeadClaim {
    pub peer_ref: String,
    pub claim_ref: crate::world_head::WorldHeadClaimRef,
    pub claim: crate::world_head::WorldHeadClaim,
    pub authentication: crate::world_head::WorldHeadAuthenticationObservation,
    pub authority: crate::world_head::WorldHeadAuthorityObservation,
    pub currentness: crate::world_head::WorldHeadCurrentnessObservation,
    pub encoded_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldClaimAdmissionRequest {
    pub claims: Vec<RemoteWorldHeadClaim>,
    pub current: Option<crate::world_head::WorldHeadState>,
    pub history: Vec<crate::world_head::WorldCommitHistoryNode>,
    pub policy: crate::world_head::WorldHeadPolicy,
    pub bounds: crate::world_head::WorldHeadBounds,
    pub max_claims: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldClaimDenial {
    pub claim_ref: crate::world_head::WorldHeadClaimRef,
    pub issues: Vec<crate::world_head::WorldHeadIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldClaimAdmission {
    pub admitted: Vec<crate::world_head::WorldHeadTransitionPlan>,
    pub denied: Vec<WorldClaimDenial>,
    pub conflict: Option<crate::world_head::WorldHeadConflictSet>,
    pub selected_claim: Option<crate::world_head::WorldHeadClaimRef>,
    pub head_mutation_authorized: bool,
    pub non_claims: Vec<String>,
}
