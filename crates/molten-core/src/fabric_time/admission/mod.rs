#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod checks;

const MAX_PROFILE_TIMERS: u64 = 65_536;
pub(super) const MAX_PROFILE_RUNNABLES: u64 = 65_536;
const MAX_PROFILE_ENTROPY_REQUEST_BYTES: u64 = 1_048_576;
const MAX_PROFILE_ENTROPY_TOTAL_BYTES: u64 = 1_073_741_824;
pub(super) const MAX_PROFILE_CONCURRENCY: u64 = 4_096;
pub(super) const MAX_PROFILE_QUEUE_DEPTH: u64 = 65_536;
const MAX_PROFILE_FAIRNESS_TURNS: u64 = 1_000_000;
const REQUIRED_DOMAIN_COUNT: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum TimeDomain {
    WallClock,
    Monotonic,
    Logical,
    Virtual,
}

impl TimeDomain {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WallClock => "wall-clock",
            Self::Monotonic => "monotonic",
            Self::Logical => "logical",
            Self::Virtual => "virtual",
        }
    }
}

pub const REQUIRED_TIME_DOMAINS: [TimeDomain; REQUIRED_DOMAIN_COUNT] = [
    TimeDomain::WallClock,
    TimeDomain::Monotonic,
    TimeDomain::Logical,
    TimeDomain::Virtual,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TimeProfileKind {
    Live,
    DeterministicSimulation,
}

impl TimeProfileKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::DeterministicSimulation => "deterministic-simulation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TimeEvidenceMode {
    Aggregate,
    SelectedSemanticBoundaries,
}

impl TimeEvidenceMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Aggregate => "aggregate",
            Self::SelectedSemanticBoundaries => "selected-semantic-boundaries",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeProfileDescriptor {
    pub schema: String,
    pub profile_id: String,
    pub profile_ref: String,
    pub kind: TimeProfileKind,
    pub supported_domains: Vec<TimeDomain>,
    pub max_span_ticks: u64,
    pub max_uncertainty_ticks: u64,
    pub max_timers: u64,
    pub max_runnables: u64,
    pub max_entropy_request_bytes: u64,
    pub max_entropy_total_bytes: u64,
    pub max_scheduler_concurrency: u64,
    pub max_scheduler_queue_depth: u64,
    pub fairness_bound_turns: Option<u64>,
    pub scheduler_policy: super::SchedulerPolicy,
    pub evidence_mode: TimeEvidenceMode,
    pub non_claims: Vec<super::TimeNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedTimeProfile {
    pub profile_id: String,
    pub profile_ref: String,
    pub kind: TimeProfileKind,
    pub supported_domains: Vec<TimeDomain>,
    pub max_span_ticks: u64,
    pub max_uncertainty_ticks: u64,
    pub max_timers: u64,
    pub max_runnables: u64,
    pub max_entropy_request_bytes: u64,
    pub max_entropy_total_bytes: u64,
    pub max_scheduler_concurrency: u64,
    pub max_scheduler_queue_depth: u64,
    pub fairness_bound_turns: Option<u64>,
    pub scheduler_policy: super::SchedulerPolicy,
    pub evidence_mode: TimeEvidenceMode,
    pub non_claims: Vec<super::TimeNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeProfileIssue {
    SchemaMismatch {
        actual: String,
        expected: String,
    },
    MalformedId {
        field: &'static str,
        value: String,
    },
    MalformedRef {
        field: &'static str,
        value: String,
    },
    DuplicateDomain,
    MissingDomain(TimeDomain),
    ZeroLimit(&'static str),
    HardLimitExceeded {
        field: &'static str,
        actual: u64,
        maximum: u64,
    },
    InconsistentLimits {
        smaller: &'static str,
        larger: &'static str,
    },
    DuplicateNonClaim,
    MissingNonClaim(super::TimeNonClaim),
    TooManyItems {
        field: &'static str,
        actual: usize,
        maximum: usize,
    },
}

// r[impl molten.fabric_time.time_domains]
// r[impl molten.fabric_time.non_claims]
pub fn admit_time_profile(descriptor: &TimeProfileDescriptor) -> Result<AdmittedTimeProfile, Vec<TimeProfileIssue>> {
    let mut issues = Vec::new();
    if descriptor.schema != super::FABRIC_TIME_PROFILE_SCHEMA {
        issues.push(TimeProfileIssue::SchemaMismatch {
            actual: descriptor.schema.clone(),
            expected: super::FABRIC_TIME_PROFILE_SCHEMA.to_string(),
        });
    }
    checks::validate_identity(descriptor, &mut issues);
    checks::validate_domains(descriptor, &mut issues);
    checks::validate_limits(descriptor, &mut issues);
    checks::validate_non_claims(descriptor, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut supported_domains = descriptor.supported_domains.clone();
    supported_domains.sort();
    let mut non_claims = descriptor.non_claims.clone();
    non_claims.sort();
    debug_assert_eq!(supported_domains.len(), descriptor.supported_domains.len());
    debug_assert!(descriptor.max_timers > 0 && descriptor.max_runnables > 0);
    Ok(AdmittedTimeProfile {
        profile_id: descriptor.profile_id.clone(),
        profile_ref: descriptor.profile_ref.clone(),
        kind: descriptor.kind,
        supported_domains,
        max_span_ticks: descriptor.max_span_ticks,
        max_uncertainty_ticks: descriptor.max_uncertainty_ticks,
        max_timers: descriptor.max_timers,
        max_runnables: descriptor.max_runnables,
        max_entropy_request_bytes: descriptor.max_entropy_request_bytes,
        max_entropy_total_bytes: descriptor.max_entropy_total_bytes,
        max_scheduler_concurrency: descriptor.max_scheduler_concurrency,
        max_scheduler_queue_depth: descriptor.max_scheduler_queue_depth,
        fairness_bound_turns: descriptor.fairness_bound_turns,
        scheduler_policy: descriptor.scheduler_policy,
        evidence_mode: descriptor.evidence_mode,
        non_claims,
    })
}
