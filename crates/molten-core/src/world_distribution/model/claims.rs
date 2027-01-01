#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteReplicaHeadClaim {
    pub peer_ref: String,
    pub claim_ref: crate::world_head::WorldHeadClaimRef,
    pub claim: crate::world_head::TipClaim,
    pub authentication: crate::world_head::TipAuthenticationObservation,
    pub authority: crate::world_head::TipAuthorityObservation,
    pub currentness: crate::world_head::TipCurrentnessObservation,
    pub encoded_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaClaimAdmissionRequest {
    pub claims: Vec<RemoteReplicaHeadClaim>,
    pub current: Option<crate::world_head::TipState>,
    pub history: Vec<crate::world_head::TipCommitHistoryNode>,
    pub policy: crate::world_head::TipPolicy,
    pub bounds: crate::world_head::TipBounds,
    pub max_claims: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaClaimDenial {
    pub claim_ref: crate::world_head::WorldHeadClaimRef,
    pub issues: Vec<crate::world_head::TipError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaClaimAdmission {
    pub admitted: Vec<crate::world_head::TipTransitionPlan>,
    pub denied: Vec<ReplicaClaimDenial>,
    pub conflict: Option<crate::world_head::TipConflictSet>,
    pub selected_claim: Option<crate::world_head::WorldHeadClaimRef>,
    pub head_mutation_authorized: bool,
    pub non_claims: Vec<String>,
}
