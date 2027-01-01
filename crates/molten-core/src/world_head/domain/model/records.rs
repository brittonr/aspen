#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipClaim {
    pub branch_id: super::super::TipBranchId,
    pub branch_class: super::super::TipBranchClass,
    pub expected_head: Option<crate::world_commit::WorldCommitRef>,
    pub successor_head: crate::world_commit::WorldCommitRef,
    pub expected_generation: u64,
    pub successor_generation: u64,
    pub purpose: super::super::TipPurpose,
    pub policy_ref: super::super::WorldHeadPolicyRef,
    pub source_heads: Vec<crate::world_commit::WorldCommitRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipState {
    pub branch_id: super::super::TipBranchId,
    pub branch_class: super::super::TipBranchClass,
    pub head: crate::world_commit::WorldCommitRef,
    pub generation: u64,
    pub policy_ref: super::super::WorldHeadPolicyRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipCommitHistoryNode {
    pub commit: crate::world_commit::WorldCommitRef,
    pub parents: Vec<crate::world_commit::WorldCommitRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipPolicy {
    pub policy_ref: super::super::WorldHeadPolicyRef,
    pub allowed_branch_classes: alloc::collections::BTreeSet<super::super::TipBranchClass>,
    pub allowed_purposes: alloc::collections::BTreeSet<super::super::TipPurpose>,
    pub allowed_signer_roles: alloc::collections::BTreeSet<super::super::TipSignerRole>,
    pub signature_threshold: usize,
    pub max_conflicts: u32,
    pub allow_recovery: bool,
    pub require_independent_recovery_currentness: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipSignerObservation {
    pub key_identity_ref: String,
    /// Role named by the trusted policy key that verified the signed statement; `None` when no
    /// trusted key binds the signer to a world-head role.
    pub role: Option<super::super::TipSignerRole>,
    pub authenticated: bool,
    pub current: bool,
    pub revoked: bool,
    pub authority_admitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipAuthenticationObservation {
    pub statement_ref: super::super::WorldHeadStatementRef,
    pub decision_ref: super::super::WorldHeadAuthenticationDecisionRef,
    pub passed: bool,
    pub purpose_matches: bool,
    pub policy_matches: bool,
    pub signers: Vec<TipSignerObservation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipAuthorityObservation {
    pub authority_ref: super::super::WorldHeadAuthorityRef,
    pub policy_ref: super::super::WorldHeadPolicyRef,
    pub admitted: bool,
    pub observed_generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipCurrentnessObservation {
    pub durable_generation_observed: bool,
    pub independent_ref: Option<super::super::WorldHeadCurrentnessRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipPlanRequest {
    pub claim_ref: super::super::WorldHeadClaimRef,
    pub claim: TipClaim,
    pub current: Option<TipState>,
    pub history: Vec<TipCommitHistoryNode>,
    pub policy: TipPolicy,
    pub authentication: TipAuthenticationObservation,
    pub authority: TipAuthorityObservation,
    pub currentness: TipCurrentnessObservation,
    pub bounds: super::limits::TipBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipTransitionPlan {
    pub claim_ref: super::super::WorldHeadClaimRef,
    pub before: Option<TipState>,
    pub after: TipState,
    pub choregraph_before_identity: Option<String>,
    pub choregraph_after_identity: String,
    pub currentness: super::super::TipCurrentnessClass,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TipConflictMember {
    pub claim_ref: super::super::WorldHeadClaimRef,
    pub successor_head: crate::world_commit::WorldCommitRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipConflictSet {
    pub branch_id: super::super::TipBranchId,
    pub expected_head: crate::world_commit::WorldCommitRef,
    pub expected_generation: u64,
    pub members: Vec<TipConflictMember>,
    pub conflict_ref: String,
}
