//! The acceleration's own production-admission decision: pure and fail-closed.
//!
//! A production selection admits only when every input binds the exact acceleration descriptor
//! in one declared, non-loopback environment: the base engine's production decision receipt
//! (`warrant`), accepted evidence for every [`ProductionEvidenceClass`], a benchmark verdict that
//! meets both its non-regression and benefit thresholds, the descriptor's own rollback posture,
//! and an operator approval inside its validity window that accepts exactly those thresholds and
//! reviews exactly those refs. Anything missing, mismatched, malformed, or expired denies with
//! a typed [`ProductionIssue`]. Composite admission has no source for evidence, benchmark
//! verdicts, or approvals, so every production selection it sees still denies.
//!
//! [`OperatorApprovalReceipt`] is the acceleration's own operator approval (decision H3); the shell
//! owns its canonical Preserves value and ref.

mod checks;
mod intake;
mod records;

pub use intake::BenchmarkInputRefs;
pub use intake::benchmark_input;
pub use records::*;

/// What is asked: production admission of this exact descriptor, whose canonical ref the shell
/// computes, at `evaluated_at` (Unix seconds; without it no approval window can be checked).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProductionRequest<'a> {
    pub descriptor: &'a crate::acceleration::blueprint::ProfileDescriptor,
    pub descriptor_ref: &'a str,
    pub evaluated_at: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProductionInput<'a> {
    pub request: ProductionRequest<'a>,
    pub base_receipt: &'a crate::acceleration::warrant::BaseProductionAdmission,
    pub evidence: Option<&'a ProductionEvidence>,
    pub benchmark_verdict: Option<&'a BenchmarkDecision>,
    pub approval: Option<&'a OperatorApprovalReceipt>,
    pub rollback_ref: &'a str,
}

/// What an operator approval binds that its receipt must match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ApprovalSubject {
    Thresholds,
    Descriptor,
    Environment,
    FailureModel,
    ReviewedRefs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ProductionIssue {
    NotProductionSelection,
    /// The environment is empty or the loopback experimental environment.
    UndeclaredEnvironment,
    EmptyDescriptorRef,
    BaseNotProductionAdmitted,
    BaseReceiptMismatch,
    EvidenceMissing,
    EvidenceIncomplete(ProductionEvidenceClass),
    /// The evidence ref differs from the one the descriptor itself binds.
    EvidenceMismatch(ProductionEvidenceClass),
    EvidenceOutOfScope,
    FailureModelUndeclared,
    BenchmarkVerdictMissing,
    BenchmarkOutOfScope,
    BenchmarkRegression,
    BenchmarkNoBenefit,
    /// The benchmark was measured against a threshold set no operator accepted (H3).
    BenchmarkThresholdsUnaccepted,
    /// The benchmark ran on loopback, not in a declared RTT-bound environment (H1).
    BenchmarkLoopback,
    RollbackUndeclared,
    RollbackMismatch,
    ApprovalMissing,
    ApprovalMalformed,
    ApprovalMismatch(ApprovalSubject),
    ApprovalWindowExceeded,
    ApprovalNotYetValid,
    ApprovalExpired,
    EvaluationTimeMissing,
}

impl core::fmt::Display for ProductionIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::EvidenceIncomplete(class) => write!(formatter, "evidence-incomplete:{class:?}"),
            Self::EvidenceMismatch(class) => write!(formatter, "evidence-mismatch:{class:?}"),
            Self::ApprovalMismatch(subject) => write!(formatter, "approval-mismatch:{subject:?}"),
            Self::NotProductionSelection => formatter.write_str("not-production-selection"),
            Self::UndeclaredEnvironment => formatter.write_str("undeclared-environment"),
            Self::EmptyDescriptorRef => formatter.write_str("empty-descriptor-ref"),
            Self::BaseNotProductionAdmitted => formatter.write_str("base-not-production-admitted"),
            Self::BaseReceiptMismatch => formatter.write_str("base-receipt-mismatch"),
            Self::EvidenceMissing => formatter.write_str("evidence-missing"),
            Self::EvidenceOutOfScope => formatter.write_str("evidence-out-of-scope"),
            Self::FailureModelUndeclared => formatter.write_str("failure-model-undeclared"),
            Self::BenchmarkVerdictMissing => formatter.write_str("benchmark-verdict-missing"),
            Self::BenchmarkOutOfScope => formatter.write_str("benchmark-out-of-scope"),
            Self::BenchmarkRegression => formatter.write_str("benchmark-regression"),
            Self::BenchmarkNoBenefit => formatter.write_str("benchmark-no-benefit"),
            Self::BenchmarkThresholdsUnaccepted => formatter.write_str("benchmark-thresholds-unaccepted"),
            Self::BenchmarkLoopback => formatter.write_str("benchmark-loopback"),
            Self::RollbackUndeclared => formatter.write_str("rollback-undeclared"),
            Self::RollbackMismatch => formatter.write_str("rollback-mismatch"),
            Self::ApprovalMissing => formatter.write_str("approval-missing"),
            Self::ApprovalMalformed => formatter.write_str("approval-malformed"),
            Self::ApprovalWindowExceeded => formatter.write_str("approval-window-exceeded"),
            Self::ApprovalNotYetValid => formatter.write_str("approval-not-yet-valid"),
            Self::ApprovalExpired => formatter.write_str("approval-expired"),
            Self::EvaluationTimeMissing => formatter.write_str("evaluation-time-missing"),
        }
    }
}

impl core::error::Error for ProductionIssue {}

/// The admitted scope: this exact acceleration over this exact base, in one environment, until
/// the approval expires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedProductionScope {
    pub acceleration: crate::acceleration::blueprint::ProfileIdentity,
    pub base: crate::acceleration::blueprint::BaseEngineIdentity,
    pub descriptor_ref: alloc::string::String,
    pub environment_ref: alloc::string::String,
    pub base_decision_ref: alloc::string::String,
    pub approval_ref: alloc::string::String,
    pub rollback_ref: alloc::string::String,
    pub expires_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ProductionDecision {
    Denied(alloc::vec::Vec<ProductionIssue>),
    Admitted(alloc::boxed::Box<AdmittedProductionScope>),
}

// r[impl molten.consensus.fast_path_acceleration.production_admission]
pub fn decide_production(input: &ProductionInput<'_>) -> ProductionDecision {
    let request = &input.request;
    let mut issues: alloc::vec::Vec<ProductionIssue> = checks::scope_issues(request).collect();
    issues.extend(base_receipt_issue(request.descriptor, input.base_receipt));
    issues.extend(checks::evidence_issues(request, input.evidence));
    issues.extend(checks::benchmark_issues(request, input.benchmark_verdict));
    issues.extend(checks::rollback_issue(request, input.rollback_ref));
    issues.extend(checks::approval_issues(input));
    issues.sort();
    issues.dedup();
    let (true, crate::acceleration::warrant::BaseProductionAdmission::Receipted(receipt), Some(approval)) =
        (issues.is_empty(), input.base_receipt, input.approval)
    else {
        return ProductionDecision::Denied(issues);
    };
    debug_assert!(issues.is_empty());
    debug_assert!(!approval.approval_ref.trim().is_empty());
    ProductionDecision::Admitted(alloc::boxed::Box::new(AdmittedProductionScope {
        acceleration: request.descriptor.identity.clone(),
        base: request.descriptor.base.clone(),
        descriptor_ref: alloc::string::String::from(request.descriptor_ref),
        environment_ref: request.descriptor.environment.environment_ref.clone(),
        base_decision_ref: receipt.decision_ref.clone(),
        approval_ref: approval.approval_ref.clone(),
        rollback_ref: alloc::string::String::from(input.rollback_ref),
        expires_at: approval.expires_at,
    }))
}

/// A base decision denies, or receipts another base, another environment, or no decision.
// r[impl molten.consensus.fast_path_acceleration.production_admission]
pub fn base_receipt_issue(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
    base: &crate::acceleration::warrant::BaseProductionAdmission,
) -> Option<ProductionIssue> {
    match base {
        crate::acceleration::warrant::BaseProductionAdmission::Denied(_) => {
            Some(ProductionIssue::BaseNotProductionAdmitted)
        }
        crate::acceleration::warrant::BaseProductionAdmission::Receipted(receipt) => {
            let is_mismatched = receipt.base != descriptor.base
                || receipt.environment_ref != descriptor.environment.environment_ref
                || receipt.decision_ref.trim().is_empty();
            is_mismatched.then_some(ProductionIssue::BaseReceiptMismatch)
        }
    }
}
