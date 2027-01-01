//! Profiles, contexts and non-claims shared by every observability record.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod plumbing;
mod signals;
mod sweep;
mod verdicts;

pub use plumbing::*;
pub use signals::*;
pub use sweep::*;
pub use verdicts::*;

mod core_schemas {
    pub const OBSERVATION_PROFILE_SCHEMA: &str = "molten.fabric-observability.profile.v1";
    pub const METRIC_DESCRIPTOR_SCHEMA: &str = "molten.fabric-observability.metric-descriptor.v1";
    pub const METRIC_SAMPLE_SCHEMA: &str = "molten.fabric-observability.metric-sample.v1";
    pub const OBSERVATION_EVENT_SCHEMA: &str = "molten.fabric-observability.event.v1";
    pub const HEALTH_INPUT_SCHEMA: &str = "molten.fabric-observability.health-input.v1";
    pub const HEALTH_DECISION_SCHEMA: &str = "molten.fabric-observability.health-decision.v1";
    pub const READINESS_POLICY_SCHEMA: &str = "molten.fabric-observability.readiness-policy.v1";
    pub const INTEGRITY_PLAN_SCHEMA: &str = "molten.fabric-observability.integrity-plan.v1";
    pub const SCAN_OBSERVATION_SCHEMA: &str = "molten.fabric-observability.scan-observation.v1";
    pub const INTEGRITY_FINDING_SCHEMA: &str = "molten.fabric-observability.integrity-finding.v1";
}
mod adapter_schemas {
    pub const INTEGRITY_RESULT_SCHEMA: &str = "molten.fabric-observability.integrity-result.v1";
    pub const OBSERVATION_ADAPTER_PROFILE_SCHEMA: &str = "molten.fabric-observability.adapter-profile.v1";
    pub const OBSERVATION_ADAPTER_OUTCOME_SCHEMA: &str = "molten.fabric-observability.adapter-outcome.v1";
    pub const OBSERVATION_ADAPTER_STATUS_SCHEMA: &str = "molten.fabric-observability.adapter-status.v1";
    pub const OBSERVATION_SNAPSHOT_SCHEMA: &str = "molten.fabric-observability.snapshot.v1";
    pub const INTEGRITY_MUTATION_AUTHORITY_SCHEMA: &str = "molten.fabric-observability.mutation-authority.v1";
    pub const MAX_OBSERVATION_TEXT_BYTES: usize = 256;
    pub const MAX_OBSERVATION_REFS: usize = 256;
}
pub(crate) const ADJACENT_PAIR_WIDTH: usize = 2;

const HEALTHY_SEVERITY: u8 = 0;
const DEGRADED_SEVERITY: u8 = 1;
const UNAVAILABLE_SEVERITY: u8 = 2;
const FAILED_SEVERITY: u8 = 3;

mod claims {
    const REQUIRED_NON_CLAIM_COUNT: usize = 7;
    pub const REQUIRED_OBSERVABILITY_NON_CLAIMS: [ObservabilityNonClaim; REQUIRED_NON_CLAIM_COUNT] = [
        ObservabilityNonClaim::NoCapabilityAuthority,
        ObservabilityNonClaim::NoRepairAuthority,
        ObservabilityNonClaim::NoServiceCorrectness,
        ObservabilityNonClaim::NoClusterTruth,
        ObservabilityNonClaim::NoReleaseReadiness,
        ObservabilityNonClaim::NoConfidentiality,
        ObservabilityNonClaim::NoCompletenessBeyondPlan,
    ];

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum ObservabilityNonClaim {
        NoCapabilityAuthority,
        NoRepairAuthority,
        NoServiceCorrectness,
        NoClusterTruth,
        NoReleaseReadiness,
        NoConfidentiality,
        NoCompletenessBeyondPlan,
    }

    impl ObservabilityNonClaim {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::NoCapabilityAuthority => "observation-does-not-grant-capability-authority",
                Self::NoRepairAuthority => "finding-does-not-grant-repair-authority",
                Self::NoServiceCorrectness => "health-does-not-prove-service-correctness",
                Self::NoClusterTruth => "local-observation-does-not-prove-cluster-truth",
                Self::NoReleaseReadiness => "readiness-does-not-prove-release-eligibility",
                Self::NoConfidentiality => "redaction-does-not-prove-confidentiality",
                Self::NoCompletenessBeyondPlan => "scan-does-not-prove-completeness-beyond-plan",
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationBounds {
    pub max_descriptors: usize,
    pub max_labels_per_sample: usize,
    pub max_label_name_bytes: usize,
    pub max_label_value_bytes: usize,
    pub max_series: usize,
    pub max_events: usize,
    pub max_event_detail_bytes: usize,
    pub max_queued_bytes: u64,
    pub max_snapshots: usize,
    pub max_scan_items: usize,
    pub max_findings: usize,
    pub max_diagnostics: usize,
    pub min_export_cadence_ticks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionRule {
    pub label_name: String,
    pub class: LabelClass,
    pub marker: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationProfile {
    pub schema: String,
    pub profile_id: String,
    pub profile_ref: String,
    pub bounds: ObservationBounds,
    pub redaction_rules: Vec<RedactionRule>,
    pub non_claims: Vec<ObservabilityNonClaim>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ClaimScope {
    LocalComponent,
    Adapter,
    SystemExtension,
    Cluster,
    Operator,
    ReleaseProduction,
}

impl ClaimScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LocalComponent => "local-component",
            Self::Adapter => "adapter",
            Self::SystemExtension => "system-extension",
            Self::Cluster => "cluster",
            Self::Operator => "operator",
            Self::ReleaseProduction => "release-production",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationContext {
    pub source_id: String,
    pub source_ref: String,
    pub profile_ref: String,
    pub scope: ClaimScope,
    pub generation: u64,
    pub observed_tick: u64,
    pub valid_until_tick: u64,
    pub resource_ref: String,
    pub evidence_refs: Vec<String>,
    pub non_claims: Vec<ObservabilityNonClaim>,
}

pub use adapter_schemas::*;
pub use claims::*;
pub use core_schemas::*;
