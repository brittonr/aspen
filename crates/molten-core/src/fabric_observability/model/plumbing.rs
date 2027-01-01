//! Exporter adapter contracts, snapshots and the shared observability issue vocabulary.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ObservationAdapterClass {
    Tracing,
    Prometheus,
    OpenTelemetry,
    DurableStateScan,
    ContentVerification,
    RuntimeCounter,
    DeterministicSimulation,
}

impl ObservationAdapterClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tracing => "tracing",
            Self::Prometheus => "prometheus",
            Self::OpenTelemetry => "opentelemetry",
            Self::DurableStateScan => "durable-state-scan",
            Self::ContentVerification => "content-verification",
            Self::RuntimeCounter => "runtime-counter",
            Self::DeterministicSimulation => "deterministic-simulation",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationAdapterProfile {
    pub schema: String,
    pub adapter_id: String,
    pub adapter_ref: String,
    pub profile_ref: String,
    pub class: ObservationAdapterClass,
    pub max_queued_bytes: u64,
    pub timeout_ticks: u64,
    pub drop_on_backpressure: bool,
    pub required: bool,
    pub evidence_refs: Vec<String>,
    pub non_claims: Vec<ObservabilityNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterDeliveryRequest {
    pub operation_ref: String,
    pub adapter_ref: String,
    pub payload_ref: String,
    pub payload_bytes: u64,
    pub submitted_tick: u64,
    pub deadline_tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum AdapterFailureClass {
    PermissionDenied,
    UnsupportedCapability,
    CorruptInput,
    AdapterFailure,
}

impl AdapterFailureClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PermissionDenied => "permission-denied",
            Self::UnsupportedCapability => "unsupported-capability",
            Self::CorruptInput => "corrupt-input",
            Self::AdapterFailure => "adapter-failure",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterRuntimeObservation {
    pub available: bool,
    pub queued_bytes: u64,
    pub completed_tick: u64,
    pub dropped_observations: u64,
    pub cancelled: bool,
    pub failure: Option<AdapterFailureClass>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum AdapterOutcomeKind {
    Submit,
    Exported,
    Unavailable,
    Backpressure,
    Timeout,
    Dropped,
    Partial,
    Stale,
    Cancelled,
    PermissionDenied,
    Unsupported,
    Corrupt,
    Failed,
}

impl AdapterOutcomeKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Submit => "submit",
            Self::Exported => "exported",
            Self::Unavailable => "unavailable",
            Self::Backpressure => "backpressure",
            Self::Timeout => "timeout",
            Self::Dropped => "dropped",
            Self::Partial => "partial",
            Self::Stale => "stale",
            Self::Cancelled => "cancelled",
            Self::PermissionDenied => "permission-denied",
            Self::Unsupported => "unsupported",
            Self::Corrupt => "corrupt",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterOutcome {
    pub operation_ref: String,
    pub adapter_ref: String,
    pub payload_ref: String,
    pub kind: AdapterOutcomeKind,
    pub dropped_observations: u64,
    pub service_policy_signal: bool,
    pub issues: Vec<ObservabilityIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationAdapterStatus {
    pub schema: String,
    pub adapter_ref: String,
    pub class: ObservationAdapterClass,
    pub kind: AdapterOutcomeKind,
    pub observed_tick: u64,
    pub queued_bytes: u64,
    pub dropped_observations: u64,
    pub evidence_refs: Vec<String>,
    pub issues: Vec<ObservabilityIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationSnapshot {
    pub schema: String,
    pub snapshot_id: String,
    pub profile_ref: String,
    pub scope: ClaimScope,
    pub generation: u64,
    pub as_of_tick: u64,
    pub valid_until_tick: u64,
    pub series: Vec<AggregatedSeries>,
    pub event_refs: Vec<String>,
    pub health_refs: Vec<String>,
    pub integrity_result_refs: Vec<String>,
    pub adapter_outcome_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub non_claims: Vec<ObservabilityNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ObservabilityIssue {
    SchemaMismatch(&'static str),
    EmptyField(&'static str),
    MalformedToken(&'static str),
    MalformedRef(&'static str),
    ZeroBound(&'static str),
    CollectionLimitExceeded(&'static str),
    DuplicateValue(&'static str),
    MissingNonClaim(&'static str),
    ProfileMismatch,
    UnsupportedLabel(String),
    LabelValueTooLarge(String),
    LabelRequiresRedaction(String),
    RedactionRuleMissing(String),
    RedactionMarkerInvalid(String),
    DescriptorMissing(String),
    DescriptorIncompatible,
    CounterRequiresSum,
    ArithmeticOverflow,
    ObservationStale(String),
    ObservationUnavailable(String),
    RequiredSourceMissing(String),
    ClaimScopeOverreach,
    MutationWithoutAuthority,
    PlanNotReadOnly,
    ScanTargetMissing(String),
    UnexpectedScanItem(String),
    ScanPlanMismatch,
    PartialScan,
    FindingLimitExceeded,
    AdapterMismatch,
    ExportFrequencyExceeded,
    QueueBoundExceeded,
    DeadlineExceeded,
    ExporterUnavailable,
    ObservationDropped,
    Cancelled,
    PermissionDenied,
    UnsupportedCapability,
    CorruptInput,
    AdapterFailure,
    TelemetryCannotGrantAuthority,
}
