#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const FABRIC_EVIDENCE_PROFILE_SCHEMA: &str = "molten.fabric.evidence-profile.v1";

const REQUIRED_SEMANTIC_BOUNDARY_COUNT: usize = 6;
const INTERNAL_BOUNDARY_COUNT: usize = 4;
const ALL_EVIDENCE_BOUNDARY_COUNT: usize = REQUIRED_SEMANTIC_BOUNDARY_COUNT + INTERNAL_BOUNDARY_COUNT;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum FabricProfileClass {
    Production,
    Diagnostic,
}

impl FabricProfileClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Production => "production",
            Self::Diagnostic => "diagnostic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum EvidenceBoundary {
    Trust,
    Lifecycle,
    Commit,
    Checkpoint,
    Failure,
    OperatorObservation,
    InternalPageRead,
    InternalPacket,
    InternalSchedulerPoll,
    InternalCacheLookup,
}

impl EvidenceBoundary {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trust => "trust",
            Self::Lifecycle => "lifecycle",
            Self::Commit => "commit",
            Self::Checkpoint => "checkpoint",
            Self::Failure => "failure",
            Self::OperatorObservation => "operator-observation",
            Self::InternalPageRead => "internal-page-read",
            Self::InternalPacket => "internal-packet",
            Self::InternalSchedulerPoll => "internal-scheduler-poll",
            Self::InternalCacheLookup => "internal-cache-lookup",
        }
    }

    pub const fn is_internal(self) -> bool {
        matches!(
            self,
            Self::InternalPageRead | Self::InternalPacket | Self::InternalSchedulerPoll | Self::InternalCacheLookup
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum EvidenceEmission {
    CanonicalBoundaryReceipt,
    BoundedAggregate,
    Omitted,
}

impl EvidenceEmission {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CanonicalBoundaryReceipt => "canonical-boundary-receipt",
            Self::BoundedAggregate => "bounded-aggregate",
            Self::Omitted => "omitted",
        }
    }
}

pub const REQUIRED_SEMANTIC_EVIDENCE_BOUNDARIES: [EvidenceBoundary; REQUIRED_SEMANTIC_BOUNDARY_COUNT] = [
    EvidenceBoundary::Trust,
    EvidenceBoundary::Lifecycle,
    EvidenceBoundary::Commit,
    EvidenceBoundary::Checkpoint,
    EvidenceBoundary::Failure,
    EvidenceBoundary::OperatorObservation,
];

pub const INTERNAL_EVIDENCE_BOUNDARIES: [EvidenceBoundary; INTERNAL_BOUNDARY_COUNT] = [
    EvidenceBoundary::InternalPageRead,
    EvidenceBoundary::InternalPacket,
    EvidenceBoundary::InternalSchedulerPoll,
    EvidenceBoundary::InternalCacheLookup,
];

pub const ALL_EVIDENCE_BOUNDARIES: [EvidenceBoundary; ALL_EVIDENCE_BOUNDARY_COUNT] = [
    EvidenceBoundary::Trust,
    EvidenceBoundary::Lifecycle,
    EvidenceBoundary::Commit,
    EvidenceBoundary::Checkpoint,
    EvidenceBoundary::Failure,
    EvidenceBoundary::OperatorObservation,
    EvidenceBoundary::InternalPageRead,
    EvidenceBoundary::InternalPacket,
    EvidenceBoundary::InternalSchedulerPoll,
    EvidenceBoundary::InternalCacheLookup,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct EvidenceRule {
    pub boundary: EvidenceBoundary,
    pub emission: EvidenceEmission,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabricEvidenceProfile {
    pub schema: String,
    pub profile_id: String,
    pub class: FabricProfileClass,
    pub rules: Vec<EvidenceRule>,
    pub aggregate_limit_ref: Option<String>,
    pub non_claims: Vec<super::super::FabricNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabricEvidenceProfileSummary {
    pub profile_id: String,
    pub class: FabricProfileClass,
    pub rules: Vec<EvidenceRule>,
    pub aggregate_limit_ref: Option<String>,
    pub non_claims: Vec<super::super::FabricNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FabricEvidenceIssue {
    SchemaMismatch { actual: String, expected: String },
    MalformedProfileId(String),
    TooManyRules { actual: usize, maximum: usize },
    DuplicateBoundary(EvidenceBoundary),
    MissingBoundary(EvidenceBoundary),
    SemanticBoundaryNotCanonical(EvidenceBoundary),
    ProductionPerOperationInternalReceipt(EvidenceBoundary),
    MissingAggregateLimitRef,
    MalformedAggregateLimitRef(String),
    TooManyNonClaims { actual: usize, maximum: usize },
    DuplicateNonClaim,
    MissingNonClaim(super::super::FabricNonClaim),
}
