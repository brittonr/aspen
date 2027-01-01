#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PerfMetricKind {
    LogicalBytes,
    PhysicalBytesWritten,
    NewObjects,
    ReusedObjects,
    CopiedPages,
    MappedPages,
    TraversedReferences,
    ComparedKeys,
    EmittedConflicts,
    TransferredBytes,
    RetainedObjects,
    PlannedDeletions,
}

impl PerfMetricKind {
    pub const ALL: [Self; super::WORLD_BENCHMARK_METRIC_COUNT] = [
        Self::LogicalBytes,
        Self::PhysicalBytesWritten,
        Self::NewObjects,
        Self::ReusedObjects,
        Self::CopiedPages,
        Self::MappedPages,
        Self::TraversedReferences,
        Self::ComparedKeys,
        Self::EmittedConflicts,
        Self::TransferredBytes,
        Self::RetainedObjects,
        Self::PlannedDeletions,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LogicalBytes => "logical-bytes",
            Self::PhysicalBytesWritten => "physical-bytes-written",
            Self::NewObjects => "new-objects",
            Self::ReusedObjects => "reused-objects",
            Self::CopiedPages => "copied-pages",
            Self::MappedPages => "mapped-pages",
            Self::TraversedReferences => "traversed-references",
            Self::ComparedKeys => "compared-keys",
            Self::EmittedConflicts => "emitted-conflicts",
            Self::TransferredBytes => "transferred-bytes",
            Self::RetainedObjects => "retained-objects",
            Self::PlannedDeletions => "planned-deletions",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PerfMetric {
    pub kind: PerfMetricKind,
    pub value: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfSnapshotBinding {
    pub descriptor_ref: String,
    pub source_revision: String,
    pub completeness_profile: String,
    pub memory_bytes: u64,
    pub closure_members: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfOutcome {
    pub operation: super::PerfOperation,
    pub repetition: u32,
    pub adapter_ref: String,
    pub metrics: Vec<PerfMetric>,
    pub duration_nanoseconds: Option<u64>,
    pub peak_memory_bytes: Option<u64>,
    pub snapshot: Option<PerfSnapshotBinding>,
    pub physical_measurement_independent: bool,
}

impl PerfOutcome {
    pub fn metric(&self, kind: PerfMetricKind) -> Option<u64> {
        self.metrics.iter().find(|metric| metric.kind == kind).map(|metric| metric.value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfPreparationObservation {
    pub dataset_ref: String,
    pub source_revision: String,
    pub preparation: super::PerfPreparation,
    pub prior_objects_available: bool,
    pub preparation_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfPlan {
    pub schema: String,
    pub plan_ref: String,
    pub profile_ref: String,
    pub source_revision: String,
    pub dataset_ref: String,
    pub class: super::PerfClass,
    pub preparation: super::PerfPreparation,
    pub operations: Vec<super::PerfOperation>,
    pub repetitions: u32,
    pub adapters: Vec<String>,
    pub hardware_cohort: String,
    pub bounds: super::PerfBounds,
    pub thresholds: Vec<super::PerfThreshold>,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfThresholdOutcome {
    pub name: String,
    pub metric: PerfMetricKind,
    pub observed_maximum: u64,
    pub admitted_maximum: u64,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfUnsupportedRow {
    pub operation: super::PerfOperation,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfReceipt {
    pub schema: String,
    pub receipt_ref: String,
    pub plan_ref: String,
    pub consumer_id: String,
    pub profile_ref: String,
    pub source_revision: String,
    pub dataset_ref: String,
    pub preparation: super::PerfPreparation,
    pub class: super::PerfClass,
    pub adapters: Vec<String>,
    pub hardware_cohort: String,
    pub bounds: super::PerfBounds,
    pub results: Vec<PerfOutcome>,
    pub threshold_results: Vec<PerfThresholdOutcome>,
    pub unsupported_rows: Vec<PerfUnsupportedRow>,
    pub accepted: bool,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfComparison {
    pub schema: String,
    pub left_receipt_ref: String,
    pub right_receipt_ref: String,
    pub comparable: bool,
    pub diagnostics: Vec<String>,
    pub non_claims: Vec<String>,
}
