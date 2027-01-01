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
pub struct WorldHeadClaim {
    pub branch_id: super::WorldBranchId,
    pub branch_class: super::WorldBranchClass,
    pub expected_head: Option<crate::world_commit::WorldCommitRef>,
    pub successor_head: crate::world_commit::WorldCommitRef,
    pub expected_generation: u64,
    pub successor_generation: u64,
    pub purpose: super::WorldHeadPurpose,
    pub policy_ref: super::WorldHeadPolicyRef,
    pub source_heads: Vec<crate::world_commit::WorldCommitRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadState {
    pub branch_id: super::WorldBranchId,
    pub branch_class: super::WorldBranchClass,
    pub head: crate::world_commit::WorldCommitRef,
    pub generation: u64,
    pub policy_ref: super::WorldHeadPolicyRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldCommitHistoryNode {
    pub commit: crate::world_commit::WorldCommitRef,
    pub parents: Vec<crate::world_commit::WorldCommitRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadPolicy {
    pub policy_ref: super::WorldHeadPolicyRef,
    pub allowed_branch_classes: alloc::collections::BTreeSet<super::WorldBranchClass>,
    pub allowed_purposes: alloc::collections::BTreeSet<super::WorldHeadPurpose>,
    pub allowed_signer_roles: alloc::collections::BTreeSet<super::WorldHeadSignerRole>,
    pub signature_threshold: usize,
    pub max_conflicts: u32,
    pub allow_recovery: bool,
    pub require_independent_recovery_currentness: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadSignerObservation {
    pub key_identity_ref: String,
    /// Role named by the trusted policy key that verified the signed statement; `None` when no
    /// trusted key binds the signer to a world-head role.
    pub role: Option<super::WorldHeadSignerRole>,
    pub authenticated: bool,
    pub current: bool,
    pub revoked: bool,
    pub authority_admitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadAuthenticationObservation {
    pub statement_ref: super::WorldHeadStatementRef,
    pub decision_ref: super::WorldHeadAuthenticationDecisionRef,
    pub passed: bool,
    pub purpose_matches: bool,
    pub policy_matches: bool,
    pub signers: Vec<WorldHeadSignerObservation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadAuthorityObservation {
    pub authority_ref: super::WorldHeadAuthorityRef,
    pub policy_ref: super::WorldHeadPolicyRef,
    pub admitted: bool,
    pub observed_generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadCurrentnessObservation {
    pub durable_generation_observed: bool,
    pub independent_ref: Option<super::WorldHeadCurrentnessRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadBounds {
    pub max_history_nodes: usize,
    pub max_parents_per_commit: usize,
    pub max_signers: usize,
    pub max_conflicts: u32,
}

impl WorldHeadBounds {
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
pub struct WorldHeadPlanRequest {
    pub claim_ref: super::WorldHeadClaimRef,
    pub claim: WorldHeadClaim,
    pub current: Option<WorldHeadState>,
    pub history: Vec<WorldCommitHistoryNode>,
    pub policy: WorldHeadPolicy,
    pub authentication: WorldHeadAuthenticationObservation,
    pub authority: WorldHeadAuthorityObservation,
    pub currentness: WorldHeadCurrentnessObservation,
    pub bounds: WorldHeadBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadTransitionPlan {
    pub claim_ref: super::WorldHeadClaimRef,
    pub before: Option<WorldHeadState>,
    pub after: WorldHeadState,
    pub choregraph_before_identity: Option<String>,
    pub choregraph_after_identity: String,
    pub currentness: super::WorldHeadCurrentnessClass,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct WorldHeadConflictMember {
    pub claim_ref: super::WorldHeadClaimRef,
    pub successor_head: crate::world_commit::WorldCommitRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadConflictSet {
    pub branch_id: super::WorldBranchId,
    pub expected_head: crate::world_commit::WorldCommitRef,
    pub expected_generation: u64,
    pub members: Vec<WorldHeadConflictMember>,
    pub conflict_ref: String,
}
