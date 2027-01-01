//! Provenance records, build records, verification receipts, evaluations and their inputs.
//!
//! Types that carry a canonical value are generic over the value type `V`: the kernel produces and
//! reads packed values, and the shell keeps its `IOValue` form of the same types through
//! [`Record::try_map_value`] and its siblings.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, Copy)]
pub struct RecordInput<'a> {
    pub artifact_ref: &'a str,
    pub trust_state: &'a str,
    pub source_refs: &'a [String],
    pub dependency_closure_ref: &'a str,
    pub toolchain_refs: &'a [String],
    pub builder_ref: &'a str,
    pub review_refs: &'a [String],
    pub test_refs: &'a [String],
    pub source_gate_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub build_record_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct EvaluationInput<'a, V = molten_preserves_core::model::PackedValue> {
    pub operation: &'a str,
    pub profile: &'a str,
    pub artifact_ref: &'a str,
    pub provenance_values: &'a [V],
    pub build_verification_values: &'a [V],
    pub prior_diagnostics: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct BuildParam {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy)]
pub struct BuildRecordInput<'a> {
    pub expected_artifact_ref: &'a str,
    pub source_refs: &'a [String],
    pub dependency_closure_ref: &'a str,
    pub toolchain_refs: &'a [String],
    pub build_params: &'a [BuildParam],
    pub builder_ref: &'a str,
    pub nix_derivation_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct BuildVerificationInput<'a, V = molten_preserves_core::model::PackedValue> {
    pub build_record_value: &'a V,
    pub actual_artifact_ref: &'a str,
    pub prior_diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProvenanceProfileThreshold<'a> {
    pub operation: &'a str,
    pub profile: &'a str,
    pub minimum_trust_state: &'static str,
    pub reproducible_build_verification_required: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct AdvisoryBoundaryInput<'a> {
    pub operation: &'a str,
    pub provenance_receipt_refs: &'a [String],
    pub authority_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub source_gate_refs: &'a [String],
    pub transport_refs: &'a [String],
    pub retention_refs: &'a [String],
    pub execution_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvisoryBoundaryDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
}

pub use self::outputs::*;

mod outputs {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Record<V = molten_preserves_core::model::PackedValue> {
        pub record_ref: String,
        pub artifact_ref: String,
        pub trust_state: String,
        pub source_refs: Vec<String>,
        pub dependency_closure_ref: String,
        pub toolchain_refs: Vec<String>,
        pub builder_ref: String,
        pub review_refs: Vec<String>,
        pub test_refs: Vec<String>,
        pub source_gate_refs: Vec<String>,
        pub policy_refs: Vec<String>,
        pub build_record_refs: Vec<String>,
        pub value: V,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Evaluation<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub receipt_ref: String,
        pub receipt_value: V,
        pub matched_record_ref: Option<String>,
        pub diagnostics: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct BuildRecord<V = molten_preserves_core::model::PackedValue> {
        pub record_ref: String,
        pub expected_artifact_ref: String,
        pub source_refs: Vec<String>,
        pub dependency_closure_ref: String,
        pub toolchain_refs: Vec<String>,
        pub build_params: Vec<BuildParam>,
        pub builder_ref: String,
        pub nix_derivation_refs: Vec<String>,
        pub policy_refs: Vec<String>,
        pub evidence_refs: Vec<String>,
        pub value: V,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct BuildVerification<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub receipt_ref: String,
        pub receipt_value: V,
        pub build_record_ref: String,
        pub expected_artifact_ref: String,
        pub actual_artifact_ref: String,
        pub diagnostics: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct BuildVerificationReceipt<V = molten_preserves_core::model::PackedValue> {
        pub decision: String,
        pub receipt_ref: String,
        pub expected_artifact_ref: String,
        pub actual_artifact_ref: String,
        pub build_record_ref: String,
        pub diagnostics: Vec<String>,
        pub value: V,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct BuildVerificationBinding {
        pub provenance_record_ref: String,
        pub artifact_ref: String,
        pub matched_receipt_ref: Option<String>,
        pub matched_build_record_ref: Option<String>,
        pub is_bound: bool,
        pub diagnostics: Vec<String>,
    }
}

impl<V> Record<V> {
    /// The same record with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<Record<W>, E> {
        Ok(Record {
            record_ref: self.record_ref,
            artifact_ref: self.artifact_ref,
            trust_state: self.trust_state,
            source_refs: self.source_refs,
            dependency_closure_ref: self.dependency_closure_ref,
            toolchain_refs: self.toolchain_refs,
            builder_ref: self.builder_ref,
            review_refs: self.review_refs,
            test_refs: self.test_refs,
            source_gate_refs: self.source_gate_refs,
            policy_refs: self.policy_refs,
            build_record_refs: self.build_record_refs,
            value: map(self.value)?,
        })
    }
}

impl<V> Evaluation<V> {
    /// The same evaluation with its receipt value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<Evaluation<W>, E> {
        Ok(Evaluation {
            decision: self.decision,
            receipt_ref: self.receipt_ref,
            receipt_value: map(self.receipt_value)?,
            matched_record_ref: self.matched_record_ref,
            diagnostics: self.diagnostics,
        })
    }
}

impl<V> BuildRecord<V> {
    /// The same build record with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<BuildRecord<W>, E> {
        Ok(BuildRecord {
            record_ref: self.record_ref,
            expected_artifact_ref: self.expected_artifact_ref,
            source_refs: self.source_refs,
            dependency_closure_ref: self.dependency_closure_ref,
            toolchain_refs: self.toolchain_refs,
            build_params: self.build_params,
            builder_ref: self.builder_ref,
            nix_derivation_refs: self.nix_derivation_refs,
            policy_refs: self.policy_refs,
            evidence_refs: self.evidence_refs,
            value: map(self.value)?,
        })
    }
}

impl<V> BuildVerification<V> {
    /// The same verification with its receipt value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<BuildVerification<W>, E> {
        Ok(BuildVerification {
            decision: self.decision,
            receipt_ref: self.receipt_ref,
            receipt_value: map(self.receipt_value)?,
            build_record_ref: self.build_record_ref,
            expected_artifact_ref: self.expected_artifact_ref,
            actual_artifact_ref: self.actual_artifact_ref,
            diagnostics: self.diagnostics,
        })
    }
}

impl<V> BuildVerificationReceipt<V> {
    /// The same receipt with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<BuildVerificationReceipt<W>, E> {
        Ok(BuildVerificationReceipt {
            decision: self.decision,
            receipt_ref: self.receipt_ref,
            expected_artifact_ref: self.expected_artifact_ref,
            actual_artifact_ref: self.actual_artifact_ref,
            build_record_ref: self.build_record_ref,
            diagnostics: self.diagnostics,
            value: map(self.value)?,
        })
    }
}
