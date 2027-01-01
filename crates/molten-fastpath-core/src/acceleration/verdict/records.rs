//! Typed production-admission inputs, evidence classes, benchmark decisions, and operator
//! approval receipts.

/// The one loopback environment the experimental acceleration profiles bind. It is never a
/// declared production environment.
pub const LOOPBACK_EXPERIMENTAL_ENVIRONMENT: &str = "loopback-experimental-v1";
/// The longest operator approval window honoured: 30 days, per operator decision 5 (2026-11-29).
pub const MAX_APPROVAL_SECONDS: u64 = 30 * 24 * 60 * 60;

/// Each class of evidence production acceleration must bind; the benchmark verdict and rollback
/// posture are separate inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProductionEvidenceClass {
    HazardModel,
    Simulation,
    LiveConvergence,
    ConflictDomain,
    MembershipPlacement,
    DurableRecovery,
    PartitionsAndCrashes,
    RecoveryOrdering,
    StaleEpochFencing,
    BoundedResources,
    DisabledEquivalence,
    SafeFallback,
    OperatorRecovery,
}

pub fn required_production_evidence() -> &'static [ProductionEvidenceClass] {
    &[
        ProductionEvidenceClass::HazardModel,
        ProductionEvidenceClass::Simulation,
        ProductionEvidenceClass::LiveConvergence,
        ProductionEvidenceClass::ConflictDomain,
        ProductionEvidenceClass::MembershipPlacement,
        ProductionEvidenceClass::DurableRecovery,
        ProductionEvidenceClass::PartitionsAndCrashes,
        ProductionEvidenceClass::RecoveryOrdering,
        ProductionEvidenceClass::StaleEpochFencing,
        ProductionEvidenceClass::BoundedResources,
        ProductionEvidenceClass::DisabledEquivalence,
        ProductionEvidenceClass::SafeFallback,
        ProductionEvidenceClass::OperatorRecovery,
    ]
}

/// Accepted evidence refs for one environment and failure model, one per class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionEvidence {
    pub environment_ref: alloc::string::String,
    pub failure_model_ref: alloc::string::String,
    pub refs: alloc::collections::BTreeMap<ProductionEvidenceClass, alloc::string::String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThresholdOutcome {
    Met,
    Missed,
}

/// One environment-scoped benchmark decision against a typed threshold set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkDecision {
    pub verdict_ref: alloc::string::String,
    pub descriptor_ref: alloc::string::String,
    pub environment_ref: alloc::string::String,
    /// The threshold set measured against; the operator approval must accept exactly this one.
    pub thresholds_ref: alloc::string::String,
    pub non_regression: ThresholdOutcome,
    pub benefit: ThresholdOutcome,
    /// Whether an operator accepted `thresholds_ref` (H3); an unaccepted set never admits.
    pub thresholds: crate::acceleration::ledger::ThresholdStatus,
    /// Where the benchmark ran; a loopback run measures no declared environment (H1).
    pub environment: crate::acceleration::ledger::BenchmarkEnvironment,
}

/// An operator's approval of one threshold policy for one exact acceleration descriptor, valid
/// from `approved_at` until before `expires_at` (Unix seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorApprovalReceipt {
    pub approval_ref: alloc::string::String,
    pub operator_id: alloc::string::String,
    /// The accepted benchmark threshold policy.
    pub policy_ref: alloc::string::String,
    pub descriptor_ref: alloc::string::String,
    pub environment: alloc::string::String,
    pub failure_model_ref: alloc::string::String,
    /// The refs the operator reviewed, sorted and unique.
    pub evidence_refs: alloc::vec::Vec<alloc::string::String>,
    pub approved_at: u64,
    pub expires_at: u64,
}
