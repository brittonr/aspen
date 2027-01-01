use super::super::*;
use super::sightings::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ConformanceDisposition {
    Passed,
    Failed,
    Unsupported,
}

impl ConformanceDisposition {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChaosConformanceResult {
    pub case_id: String,
    pub mutation: ChaosTamperKind,
    pub phase: FaultPhase,
    pub expected_decision: RecoveryClass,
    pub observed_decision: RecoveryClass,
    pub observation: ChaosOperationSighting,
    pub disposition: ConformanceDisposition,
    pub diagnostics: Vec<ChaosError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum UnsupportedReason {
    IndependentWitnessOwnerUnavailable,
    PhysicalFailureProfileNotExercised,
}

impl UnsupportedReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IndependentWitnessOwnerUnavailable => "independent-witness-owner-unavailable",
            Self::PhysicalFailureProfileNotExercised => "physical-failure-profile-not-exercised",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedConformanceRow {
    pub mutation: ChaosTamperKind,
    pub case_id: String,
    pub reason: UnsupportedReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ChaosNonClaim {
    UniversalCrashSafety,
    PhysicalPowerLossCoverage,
    StorageCorrectness,
    ReleaseEligibility,
}

impl ChaosNonClaim {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UniversalCrashSafety => "does-not-prove-universal-crash-safety",
            Self::PhysicalPowerLossCoverage => "does-not-prove-physical-power-loss-coverage",
            Self::StorageCorrectness => "does-not-prove-storage-correctness",
            Self::ReleaseEligibility => "does-not-establish-release-eligibility",
        }
    }
}

pub const REQUIRED_WORLD_FAULT_NON_CLAIMS: [ChaosNonClaim; REQUIRED_FAULT_NON_CLAIM_COUNT] = [
    ChaosNonClaim::UniversalCrashSafety,
    ChaosNonClaim::PhysicalPowerLossCoverage,
    ChaosNonClaim::StorageCorrectness,
    ChaosNonClaim::ReleaseEligibility,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConcurrentScheduleResult {
    pub schedule_id: String,
    pub observations: Vec<ConcurrentOperationSighting>,
    pub scheduler_choices: Vec<crate::fabric_simulation::EligibleChoice>,
    pub disposition: ConformanceDisposition,
    pub diagnostics: Vec<ChaosError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChaosConformanceReceipt {
    pub schema: &'static str,
    pub source_revision: String,
    pub inventory_ref: String,
    pub profile_ref: String,
    pub adapter_refs: Vec<String>,
    pub schedule_refs: Vec<String>,
    pub limits: ChaosLimits,
    pub results: Vec<ChaosConformanceResult>,
    pub schedules: Vec<ConcurrentScheduleResult>,
    pub subscriber: CommittedSubscriberResult,
    pub unsupported_rows: Vec<UnsupportedConformanceRow>,
    pub decision: ConformanceDisposition,
    pub mutation_authorized_by_evidence: bool,
    pub cleanup_authorized_by_evidence: bool,
    pub non_claims: Vec<ChaosNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedSubscriberResult {
    pub observation: Option<CommittedSubscriberSighting>,
    pub disposition: ConformanceDisposition,
    pub diagnostics: Vec<ChaosError>,
}
