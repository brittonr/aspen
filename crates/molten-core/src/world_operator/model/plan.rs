#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum OpsWorkflowBlockerCode {
    ProfileBlocked,
    ProfileUnsupported,
    ProfileUnavailable,
    OpaqueSemanticOperation,
    HeadObservationDenied,
    PolicyObservationDenied,
    AuthorityObservationDenied,
    ProfileObservationDenied,
    ConflictUnresolved,
    EffectObservationDenied,
    CapsuleIncomplete,
    RetentionObservationDenied,
    WitnessUnavailable,
    ExecutableExtentUnavailable,
    DependencyBlocked,
    HandlerUnavailable,
    StalePlan,
    MutableObservationDrift,
    ComponentDenied,
    ComponentOutcomeUnknown,
}

impl OpsWorkflowBlockerCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProfileBlocked => "profile-blocked",
            Self::ProfileUnsupported => "profile-unsupported",
            Self::ProfileUnavailable => "profile-unavailable",
            Self::OpaqueSemanticOperation => "opaque-semantic-operation",
            Self::HeadObservationDenied => "head-observation-denied",
            Self::PolicyObservationDenied => "policy-observation-denied",
            Self::AuthorityObservationDenied => "authority-observation-denied",
            Self::ProfileObservationDenied => "profile-observation-denied",
            Self::ConflictUnresolved => "conflict-unresolved",
            Self::EffectObservationDenied => "effect-observation-denied",
            Self::CapsuleIncomplete => "capsule-incomplete",
            Self::RetentionObservationDenied => "retention-observation-denied",
            Self::WitnessUnavailable => "witness-unavailable",
            Self::ExecutableExtentUnavailable => "executable-extent-unavailable",
            Self::DependencyBlocked => "dependency-blocked",
            Self::HandlerUnavailable => "handler-unavailable",
            Self::StalePlan => "stale-plan",
            Self::MutableObservationDrift => "mutable-observation-drift",
            Self::ComponentDenied => "component-denied",
            Self::ComponentOutcomeUnknown => "component-outcome-unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsWorkflowBlocker {
    pub operation_id: String,
    pub code: OpsWorkflowBlockerCode,
    pub evidence_ref: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum OpsOperationBlueprintState {
    Ready,
    Blocked,
}

impl OpsOperationBlueprintState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Blocked => "blocked",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsOperationBlueprintNode {
    pub operation_id: String,
    pub kind: super::OpsOperationKind,
    pub subject_ref: String,
    pub profile_ref: String,
    pub dependencies: Vec<String>,
    pub state: OpsOperationBlueprintState,
    pub blocker: Option<OpsWorkflowBlocker>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsWorkflowBlueprint {
    pub schema: &'static str,
    pub plan_ref: String,
    pub request_ref: String,
    pub world_ref: crate::world_commit::WorldCommitRef,
    pub branch_id: crate::world_head::TipBranchId,
    pub expected_head: crate::world_commit::WorldCommitRef,
    pub expected_generation: u64,
    pub policy_ref: crate::world_head::WorldHeadPolicyRef,
    pub authority_observation_ref: String,
    pub limits_ref: String,
    pub operations: Vec<OpsOperationBlueprintNode>,
    pub first_blocker: Option<OpsWorkflowBlocker>,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum OpsWorkflowIssue {
    InvalidSchema,
    InvalidLimits,
    OperationLimitExceeded,
    ProfileLimitExceeded,
    ObservationLimitExceeded,
    EmptyOperations,
    InvalidReference(&'static str),
    DuplicateOperation(String),
    DuplicateDependency(String),
    DuplicateProfile(String),
    DuplicateObservation(String),
    MissingDependency(String),
    DependencyCycle,
    ApplyOperationMissing,
    ApplyReadOnlyOperation,
    ApplyPlanMismatch,
    ApplyHeadMismatch,
    ApplyGenerationMismatch,
    ApplyPolicyMismatch,
    ApplyAuthorityMismatch,
    ApplyProfileMismatch,
    ApplyProfileDenied,
    ReceiptLimitExceeded,
    ReceiptOperationMissing(String),
    ReceiptOwnerMismatch,
    ReceiptOrderMismatch,
    ReceiptAfterBlocker,
    ReceiptOverclaimsAuthority,
    ReceiptOverclaimsDeletionAuthority,
    ReceiptContainsSensitiveMaterial,
    ReceiptMissingCompletion(String),
    IdentityLengthExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsOperationCurrentFacts {
    pub plan_ref: String,
    pub operation_id: String,
    pub observed_head: crate::world_commit::WorldCommitRef,
    pub observed_generation: u64,
    pub policy_ref: crate::world_head::WorldHeadPolicyRef,
    pub authority_observation_ref: String,
    pub profile_ref: String,
    pub profile_status: super::OpsProfileStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsOperationApplyAdmission {
    pub plan_ref: String,
    pub operation_id: String,
    pub admitted: bool,
}
