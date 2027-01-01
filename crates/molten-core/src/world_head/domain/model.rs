#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const WORLD_HEAD_CLAIM_SCHEMA: &str = "molten.world-head-claim.v1";
pub const WORLD_HEAD_CONFLICT_SCHEMA: &str = "molten.world-head-conflict.v1";
pub const WORLD_HEAD_TRANSITION_SCHEMA: &str = "molten.world-head-transition.v1";
pub const WORLD_HEAD_ARTIFACT_AUTH_DOMAIN: &str = "molten.world-head-claim.v1";
pub const WORLD_HEAD_ARTIFACT_AUTH_PROFILE: &str = "molten.crypto.ed25519-iroh.v1";
pub const WORLD_HEAD_ARTIFACT_AUTH_PURPOSE: &str = "authority";
pub const MAX_WORLD_BRANCH_ID_BYTES: usize = 128;
pub const MAX_WORLD_HEAD_SIGNERS: usize = 16;
pub const MAX_WORLD_HEAD_CONFLICTS: u32 = 16;
pub const MAX_WORLD_HEAD_HISTORY_NODES: usize = 4_096;
pub const MAX_WORLD_HEAD_PARENTS: usize = 64;
pub const MAX_WORLD_HEAD_LABEL_BYTES: usize = 128;
pub const MAX_WORLD_HEAD_METADATA_ENTRIES: usize = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipClaim {
    pub branch_id: super::TipBranchId,
    pub branch_class: super::TipBranchClass,
    pub expected_head: Option<crate::world_commit::WorldCommitRef>,
    pub successor_head: crate::world_commit::WorldCommitRef,
    pub expected_generation: u64,
    pub successor_generation: u64,
    pub purpose: super::TipPurpose,
    pub policy_ref: super::WorldHeadPolicyRef,
    pub source_heads: Vec<crate::world_commit::WorldCommitRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipState {
    pub branch_id: super::TipBranchId,
    pub branch_class: super::TipBranchClass,
    pub head: crate::world_commit::WorldCommitRef,
    pub generation: u64,
    pub policy_ref: super::WorldHeadPolicyRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipCommitHistoryNode {
    pub commit: crate::world_commit::WorldCommitRef,
    pub parents: Vec<crate::world_commit::WorldCommitRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipPolicy {
    pub policy_ref: super::WorldHeadPolicyRef,
    pub allowed_branch_classes: alloc::collections::BTreeSet<super::TipBranchClass>,
    pub allowed_purposes: alloc::collections::BTreeSet<super::TipPurpose>,
    pub allowed_signer_roles: alloc::collections::BTreeSet<super::TipSignerRole>,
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
    pub role: Option<super::TipSignerRole>,
    pub authenticated: bool,
    pub current: bool,
    pub revoked: bool,
    pub authority_admitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipAuthenticationObservation {
    pub statement_ref: super::WorldHeadStatementRef,
    pub decision_ref: super::WorldHeadAuthenticationDecisionRef,
    pub passed: bool,
    pub purpose_matches: bool,
    pub policy_matches: bool,
    pub signers: Vec<TipSignerObservation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipAuthorityObservation {
    pub authority_ref: super::WorldHeadAuthorityRef,
    pub policy_ref: super::WorldHeadPolicyRef,
    pub admitted: bool,
    pub observed_generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipCurrentnessObservation {
    pub durable_generation_observed: bool,
    pub independent_ref: Option<super::WorldHeadCurrentnessRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipBounds {
    pub max_history_nodes: usize,
    pub max_parents_per_commit: usize,
    pub max_signers: usize,
    pub max_conflicts: u32,
}

impl TipBounds {
    pub const fn standard() -> Self {
        Self {
            max_history_nodes: MAX_WORLD_HEAD_HISTORY_NODES,
            max_parents_per_commit: MAX_WORLD_HEAD_PARENTS,
            max_signers: MAX_WORLD_HEAD_SIGNERS,
            max_conflicts: MAX_WORLD_HEAD_CONFLICTS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipPlanRequest {
    pub claim_ref: super::WorldHeadClaimRef,
    pub claim: TipClaim,
    pub current: Option<TipState>,
    pub history: Vec<TipCommitHistoryNode>,
    pub policy: TipPolicy,
    pub authentication: TipAuthenticationObservation,
    pub authority: TipAuthorityObservation,
    pub currentness: TipCurrentnessObservation,
    pub bounds: TipBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipTransitionPlan {
    pub claim_ref: super::WorldHeadClaimRef,
    pub before: Option<TipState>,
    pub after: TipState,
    pub choregraph_before_identity: Option<String>,
    pub choregraph_after_identity: String,
    pub currentness: super::TipCurrentnessClass,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TipConflictMember {
    pub claim_ref: super::WorldHeadClaimRef,
    pub successor_head: crate::world_commit::WorldCommitRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipConflictSet {
    pub branch_id: super::TipBranchId,
    pub expected_head: crate::world_commit::WorldCommitRef,
    pub expected_generation: u64,
    pub members: Vec<TipConflictMember>,
    pub conflict_ref: String,
}
