//! Read-only integrity plans, scan observations and findings.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod targets {
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum IntegrityTargetKind {
        DurableRecord,
        LogEntry,
        Snapshot,
        Content,
        Index,
        Receipt,
        Checkpoint,
    }

    impl IntegrityTargetKind {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::DurableRecord => "durable-record",
                Self::LogEntry => "log-entry",
                Self::Snapshot => "snapshot",
                Self::Content => "content",
                Self::Index => "index",
                Self::Receipt => "receipt",
                Self::Checkpoint => "checkpoint",
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct IntegrityTarget {
        pub item_ref: String,
        pub kind: IntegrityTargetKind,
        pub expected_content_ref: Option<String>,
        pub expected_length: Option<u64>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct IntegrityPlan {
        pub schema: String,
        pub plan_ref: String,
        pub profile_ref: String,
        pub scope_ref: String,
        pub generation: u64,
        pub read_only: bool,
        pub require_complete: bool,
        pub max_items: usize,
        pub max_findings: usize,
        pub targets: Vec<IntegrityTarget>,
        pub resource_ref: String,
        pub policy_refs: Vec<String>,
        pub evidence_refs: Vec<String>,
        pub non_claims: Vec<super::super::ObservabilityNonClaim>,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum ScanItemStatus {
        Present,
        Missing,
        Corrupt,
        PermissionDenied,
        Unsupported,
        OverBound,
        Cancelled,
    }

    impl ScanItemStatus {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Present => "present",
                Self::Missing => "missing",
                Self::Corrupt => "corrupt",
                Self::PermissionDenied => "permission-denied",
                Self::Unsupported => "unsupported",
                Self::OverBound => "over-bound",
                Self::Cancelled => "cancelled",
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ScanObservation {
        pub schema: String,
        pub observation_ref: String,
        pub plan_ref: String,
        pub item_ref: String,
        pub kind: IntegrityTargetKind,
        pub status: ScanItemStatus,
        pub observed_content_ref: Option<String>,
        pub observed_length: Option<u64>,
        pub evidence_refs: Vec<String>,
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanCompletion {
    pub scanned_items: usize,
    pub declared_items: usize,
    pub exhausted: bool,
    pub cancelled: bool,
    pub unavailable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum FindingClass {
    Missing,
    Corrupt,
    ContentMismatch,
    LengthMismatch,
    Unexpected,
    PermissionDenied,
    Unsupported,
    OverBound,
    PartialScan,
    Cancelled,
    Unavailable,
}

impl FindingClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Corrupt => "corrupt",
            Self::ContentMismatch => "content-mismatch",
            Self::LengthMismatch => "length-mismatch",
            Self::Unexpected => "unexpected",
            Self::PermissionDenied => "permission-denied",
            Self::Unsupported => "unsupported",
            Self::OverBound => "over-bound",
            Self::PartialScan => "partial-scan",
            Self::Cancelled => "cancelled",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RepairRecommendation {
    VerifyAgain,
    RepairCandidate,
    QuarantineCandidate,
    RestoreCandidate,
    OperatorReview,
}

impl RepairRecommendation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::VerifyAgain => "verify-again",
            Self::RepairCandidate => "repair-candidate",
            Self::QuarantineCandidate => "quarantine-candidate",
            Self::RestoreCandidate => "restore-candidate",
            Self::OperatorReview => "operator-review",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrityFinding {
    pub schema: String,
    pub finding_id: String,
    pub item_ref: Option<String>,
    pub class: FindingClass,
    pub expected_ref: Option<String>,
    pub observed_ref: Option<String>,
    pub recommendation: RepairRecommendation,
    pub grants_mutation_authority: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum IntegrityDecision {
    Pass,
    Fail,
    Partial,
    Cancelled,
    Unavailable,
    Deny,
}

impl IntegrityDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Partial => "partial",
            Self::Cancelled => "cancelled",
            Self::Unavailable => "unavailable",
            Self::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrityResult {
    pub plan_ref: String,
    pub decision: IntegrityDecision,
    pub scanned_items: usize,
    pub declared_items: usize,
    pub findings: Vec<IntegrityFinding>,
    pub complete: bool,
    pub mutation_performed: bool,
    pub issues: Vec<ObservabilityIssue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum IntegrityMutationOperation {
    Repair,
    Quarantine,
    Retain,
    Recover,
    Delete,
}

impl IntegrityMutationOperation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Repair => "repair",
            Self::Quarantine => "quarantine",
            Self::Retain => "retain",
            Self::Recover => "recover",
            Self::Delete => "delete",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrityMutationAuthority {
    pub schema: String,
    pub operation: IntegrityMutationOperation,
    pub authority_ref: String,
    pub policy_ref: String,
    pub finding_refs: Vec<String>,
}

pub use targets::*;
