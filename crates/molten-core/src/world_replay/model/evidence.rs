#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackFieldDifference {
    pub root_kind: crate::world_commit::RootKind,
    pub field_path: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackObservedCommit {
    pub commit_ref: crate::world_commit::WorldCommitRef,
    pub roots: Vec<crate::world_commit::RevisionRootRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackTransitionObservation {
    pub position: u64,
    pub observed_parent: crate::world_commit::WorldCommitRef,
    pub actual: PlaybackObservedCommit,
    pub field_differences: Vec<PlaybackFieldDifference>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PlaybackDivergenceKind {
    MissingObservation,
    ParentMismatch,
    CommitMismatch,
    RootMismatch,
    UnexpectedObservation,
}

impl PlaybackDivergenceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingObservation => "missing-observation",
            Self::ParentMismatch => "parent-mismatch",
            Self::CommitMismatch => "commit-mismatch",
            Self::RootMismatch => "root-mismatch",
            Self::UnexpectedObservation => "unexpected-observation",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackDivergence {
    pub schema: String,
    pub divergence_ref: String,
    pub kind: PlaybackDivergenceKind,
    pub position: u64,
    pub expected_parent: crate::world_commit::WorldCommitRef,
    pub observed_parent: Option<crate::world_commit::WorldCommitRef>,
    pub expected_commit: crate::world_commit::WorldCommitRef,
    pub actual_commit: Option<crate::world_commit::WorldCommitRef>,
    pub root_kind: Option<crate::world_commit::RootKind>,
    pub field_path: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackComparison {
    pub complete: bool,
    pub matched_steps: usize,
    pub divergence: Option<PlaybackDivergence>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PlaybackReceiptDecision {
    Replayed,
    Diverged,
    Denied,
}

impl PlaybackReceiptDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Replayed => "replayed",
            Self::Diverged => "diverged",
            Self::Denied => "denied",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackReceipt {
    pub schema: String,
    pub receipt_ref: String,
    pub decision: PlaybackReceiptDecision,
    pub trace_ref: String,
    pub capsule_ref: String,
    pub profile_ref: String,
    pub horizon: usize,
    pub actual_transition_refs: Vec<String>,
    pub divergence_ref: Option<String>,
    pub current_admission_ref: Option<String>,
    pub dependency_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    /// The observation boundary the replay ran under.
    pub boundary: crate::world_replay::PlaybackEdgeSummary,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PlaybackImportDecision {
    Available,
    Denied,
}

impl PlaybackImportDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Denied => "denied",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackImportReceipt {
    pub schema: String,
    pub receipt_ref: String,
    pub decision: PlaybackImportDecision,
    pub capsule_ref: String,
    pub verified_members: usize,
    pub availability_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub branch_moved: bool,
    pub runtime_activated: bool,
    pub authority_granted: bool,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlaybackIssue {
    InvalidBounds(&'static str),
    InvalidSchema(&'static str),
    InvalidReference(&'static str),
    InvalidText(&'static str),
    TraceIdentityMismatch,
    CapsuleIdentityMismatch,
    PlanIdentityMismatch,
    EmptyTrace,
    StepLimitExceeded,
    MemberLimitExceeded,
    MemberByteLimitExceeded(String),
    TotalByteLimitExceeded,
    DiagnosticLimitExceeded,
    DependencyLimitExceeded,
    NonContiguousStep {
        expected: u64,
        actual: u64,
    },
    StepParentMismatch {
        position: u64,
    },
    StepProfileMismatch {
        position: u64,
    },
    UnsupportedProfile,
    LogicalCohortUnexpected,
    LogicalSnapshotDescriptorUnexpected,
    OpaqueCohortMissing,
    OpaqueSnapshotDescriptorMissing,
    DuplicateCommit(String),
    MissingCommit(String),
    CommitIdentityUnverified(String),
    CommitParentMismatch(String),
    DuplicateCommitRoot {
        commit_ref: String,
        root_kind: crate::world_commit::RootKind,
    },
    DuplicateMember(String),
    NonCanonicalMemberOrder,
    EmptyMemberRoles(String),
    TooManyMemberRoles(String),
    NonCanonicalMemberRoleOrder(String),
    InvalidMemberProtection(String),
    MissingClosureRole {
        object_ref: String,
        role: String,
    },
    UndeclaredClosureRole {
        object_ref: String,
        role: String,
    },
    FieldPathLimitExceeded,
    InvalidFieldPath,
    ObservationLimitExceeded,
    ObservationPositionMismatch {
        expected: u64,
        actual: u64,
    },
    /// The observation boundary blocks replay.
    ObservationBoundary(crate::world_replay::PlaybackEdgeBlocker),
}
