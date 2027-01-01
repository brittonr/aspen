#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum OpsComponentOwner {
    WorldCommit,
    WorldHead,
    FabricSimulation,
    WorldMerge,
    WorldReplay,
    WorldPromotion,
    WorldDistribution,
}

impl OpsComponentOwner {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WorldCommit => "world-commit",
            Self::WorldHead => "world-head",
            Self::FabricSimulation => "fabric-simulation",
            Self::WorldMerge => "world-merge",
            Self::WorldReplay => "world-replay",
            Self::WorldPromotion => "world-promotion",
            Self::WorldDistribution => "world-distribution",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum OpsOperationKind {
    Inspect,
    Checkpoint,
    Branch,
    Run,
    Diff,
    Conflicts,
    Replay,
    Simulate,
    Verify,
    Promote,
    Export,
    Import,
    GarbageCollectionPlan,
}

impl OpsOperationKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inspect => "inspect",
            Self::Checkpoint => "checkpoint",
            Self::Branch => "branch",
            Self::Run => "run",
            Self::Diff => "diff",
            Self::Conflicts => "conflicts",
            Self::Replay => "replay",
            Self::Simulate => "simulate",
            Self::Verify => "verify",
            Self::Promote => "promote",
            Self::Export => "export",
            Self::Import => "import",
            Self::GarbageCollectionPlan => "gc-plan",
        }
    }

    pub const fn is_mutating(self) -> bool {
        matches!(self, Self::Checkpoint | Self::Branch | Self::Run | Self::Promote | Self::Import)
    }

    pub const fn is_semantic_comparison(self) -> bool {
        matches!(self, Self::Diff | Self::Conflicts)
    }

    pub const fn owner(self) -> OpsComponentOwner {
        match self {
            Self::Inspect | Self::Checkpoint => OpsComponentOwner::WorldCommit,
            Self::Branch => OpsComponentOwner::WorldHead,
            Self::Run | Self::Simulate => OpsComponentOwner::FabricSimulation,
            Self::Diff | Self::Conflicts => OpsComponentOwner::WorldMerge,
            Self::Replay | Self::Verify | Self::Export | Self::Import => OpsComponentOwner::WorldReplay,
            Self::Promote => OpsComponentOwner::WorldPromotion,
            Self::GarbageCollectionPlan => OpsComponentOwner::WorldDistribution,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum OpsProfileKind {
    Logical,
    Opaque,
    WitnessedHead,
    ExecutableExtent,
}

impl OpsProfileKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Logical => "logical",
            Self::Opaque => "opaque",
            Self::WitnessedHead => "witnessed-head",
            Self::ExecutableExtent => "executable-extent",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum OpsProfileStatus {
    Admitted,
    Blocked,
    Unsupported,
    Unavailable,
}

impl OpsProfileStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admitted => "admitted",
            Self::Blocked => "blocked",
            Self::Unsupported => "unsupported",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsProfileCapability {
    pub profile_ref: String,
    pub kind: OpsProfileKind,
    pub status: OpsProfileStatus,
    pub status_ref: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum OpsExpectedObservationKind {
    Head,
    Policy,
    Authority,
    Profile,
    Conflict,
    Effect,
    CapsuleClosure,
    Retention,
    Witness,
    ExecutableExtent,
}

impl OpsExpectedObservationKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Head => "head",
            Self::Policy => "policy",
            Self::Authority => "authority",
            Self::Profile => "profile",
            Self::Conflict => "conflict",
            Self::Effect => "effect",
            Self::CapsuleClosure => "capsule-closure",
            Self::Retention => "retention",
            Self::Witness => "witness",
            Self::ExecutableExtent => "executable-extent",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsExpectedObservation {
    pub kind: OpsExpectedObservationKind,
    pub observation_ref: String,
    pub subject_ref: String,
    pub admitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsWorkflowLimits {
    pub limits_ref: String,
    pub max_operations: usize,
    pub max_dependencies_per_operation: usize,
    pub max_receipt_links: usize,
    pub max_canonical_bytes: usize,
}

impl OpsWorkflowLimits {
    pub fn standard(limits_ref: String) -> Self {
        Self {
            limits_ref,
            max_operations: super::super::MAX_WORLD_OPERATOR_OPERATIONS,
            max_dependencies_per_operation: super::super::MAX_WORLD_OPERATOR_DEPENDENCIES,
            max_receipt_links: super::super::MAX_WORLD_OPERATOR_RECEIPT_LINKS,
            max_canonical_bytes: super::super::MAX_WORLD_OPERATOR_CANONICAL_BYTES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsOperationCall {
    pub operation_id: String,
    pub kind: OpsOperationKind,
    pub subject_ref: String,
    pub profile_ref: String,
    pub dependencies: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsWorkflowCall {
    pub schema: String,
    pub request_ref: String,
    pub world_ref: crate::world_commit::WorldCommitRef,
    pub branch_id: crate::world_head::TipBranchId,
    pub expected_head: crate::world_commit::WorldCommitRef,
    pub expected_generation: u64,
    pub policy_ref: crate::world_head::WorldHeadPolicyRef,
    pub authority_observation_ref: String,
    pub limits: OpsWorkflowLimits,
    pub profiles: Vec<OpsProfileCapability>,
    pub observations: Vec<OpsExpectedObservation>,
    pub operations: Vec<OpsOperationCall>,
}
