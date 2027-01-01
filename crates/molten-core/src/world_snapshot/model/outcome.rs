use super::manifest::*;
use super::schemas::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CompatibilityVerdict {
    Compatible,
    Incomplete,
    Incompatible,
    Unsafe,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum CheckpointIssue {
    UnsupportedProfile,
    UnsupportedComponentKind,
    UnsupportedCohortFact,
    UnsupportedOwner,
    TooManyComponents,
    TooManyCohortFacts,
    DuplicateComponent(CheckpointComponentKind),
    MissingComponent(CheckpointComponentKind),
    UnexpectedComponent(CheckpointComponentKind),
    DuplicateCohortFact(CohortFactKind),
    MissingCohortFact(CohortFactKind),
    UnexpectedCohortFact(CohortFactKind),
    EmptyIdentity,
    WrongOwner(CheckpointComponentKind),
    MissingRoot(CheckpointComponentKind),
    WrongRootKind(CheckpointComponentKind),
    UnexpectedRoot(CheckpointComponentKind),
    LiveHandleCaptured,
    UnexpectedSynchronization,
    InvalidContentIdentity,
    InvalidOverlayIdentity,
    ReceiptBoundExceeded,
    ReceiptNonClaimsIncomplete,
    CohortIdentityMismatch,
    CohortMismatch(CohortFactKind),
    OpaqueMergeDenied,
    CurrentAdmissionDenied,
    EmptyClonePlan,
    ChildBoundExceeded,
    ParentMismatch,
    OverlayCollision,
    PartialOverlaySet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatibilityReport {
    pub verdict: CompatibilityVerdict,
    pub issues: Vec<CheckpointIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointDiagnostic {
    pub issue: CheckpointIssue,
    pub component: Option<CheckpointComponentKind>,
    pub cohort_fact: Option<CohortFactKind>,
}
