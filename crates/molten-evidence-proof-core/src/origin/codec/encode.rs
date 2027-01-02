//! Canonical provenance record, build record and receipt values.

use crate::denial::*;
use crate::origin::model::*;
use crate::origin::rules::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The fields of a provenance receipt.
pub(crate) struct ReceiptValueInput<'a> {
    pub(crate) decision: &'a str,
    pub(crate) operation: &'a str,
    pub(crate) profile: &'a str,
    pub(crate) artifact_ref: &'a str,
    pub(crate) trust_state: &'a str,
    pub(crate) record_ref: Option<&'a str>,
    pub(crate) build_verification_refs: &'a [String],
    pub(crate) diagnostics: &'a [String],
}

/// The fields of a build verification receipt.
pub(crate) struct BuildVerifyReceiptValueInput<'a> {
    pub(crate) decision: &'a str,
    pub(crate) expected_artifact_ref: &'a str,
    pub(crate) actual_artifact_ref: &'a str,
    pub(crate) build_record_ref: &'a str,
    pub(crate) diagnostics: &'a [String],
}

/// Inputs for building a synthetic reviewed provenance record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntheticReviewedInput<'a> {
    pub artifact_ref: &'a str,
    pub toolchain_version: &'a str,
}

/// Kind and label pair hashed into a synthetic provenance content ref.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntheticRefSpec<'a> {
    pub kind: &'a str,
    pub label: &'a str,
}

/// `<label value>` with a string field.
fn tagged_string(
    label: molten_preserves_core::view::FieldLabel<'_>,
    value: &str,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label.as_str(), vec![molten_preserves_core::build::string(value)])
}

/// `<label [ref ...]>`.
fn tagged_refs(label: &str, refs: &[String]) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![molten_preserves_core::build::refs_sequence(refs)])
}

// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn record_value(input: &RecordInput<'_>) -> Result<molten_preserves_core::model::PackedValue> {
    validate_ref(input.artifact_ref, molten_preserves_core::view::FieldLabel("provenance artifact ref"))?;
    validate_trust_state(input.trust_state)?;
    validate_refs(input.source_refs, "provenance source ref")?;
    validate_ref(
        input.dependency_closure_ref,
        molten_preserves_core::view::FieldLabel("provenance dependency closure ref"),
    )?;
    validate_refs(input.toolchain_refs, "provenance toolchain ref")?;
    validate_ref(input.builder_ref, molten_preserves_core::view::FieldLabel("provenance builder ref"))?;
    validate_refs(input.review_refs, "provenance review ref")?;
    validate_refs(input.test_refs, "provenance test ref")?;
    validate_refs(input.source_gate_refs, "provenance source-gate ref")?;
    validate_refs(input.policy_refs, "provenance policy ref")?;
    validate_refs(input.build_record_refs, "provenance build record ref")?;
    debug_assert!(!input.artifact_ref.is_empty());
    debug_assert!(!input.trust_state.is_empty());
    Ok(molten_preserves_core::build::record("provenance-record-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::PROVENANCE_RECORD_SCHEMA),
        tagged_string(molten_preserves_core::view::FieldLabel("artifact"), input.artifact_ref),
        tagged_string(molten_preserves_core::view::FieldLabel("trust-state"), input.trust_state),
        tagged_refs("source", input.source_refs),
        tagged_string(molten_preserves_core::view::FieldLabel("dependency-closure"), input.dependency_closure_ref),
        tagged_refs("toolchain", input.toolchain_refs),
        tagged_string(molten_preserves_core::view::FieldLabel("builder"), input.builder_ref),
        tagged_refs("review", input.review_refs),
        tagged_refs("tests", input.test_refs),
        tagged_refs("source-gates", input.source_gate_refs),
        tagged_refs("policy", input.policy_refs),
        tagged_refs("build-records", input.build_record_refs),
    ]))
}

/// A reviewed record whose refs are derived from `input.artifact_ref`; `input.toolchain_version`
/// names the toolchain the shell was built with.
pub fn synthetic_reviewed_record(
    input: SyntheticReviewedInput<'_>,
) -> Result<molten_preserves_core::model::PackedValue> {
    let source_refs = vec![synthetic_ref(SyntheticRefSpec {
        kind: "source",
        label: input.artifact_ref,
    })];
    let toolchain_refs = vec![synthetic_ref(SyntheticRefSpec {
        kind: "toolchain",
        label: input.toolchain_version,
    })];
    let review_refs = vec![synthetic_ref(SyntheticRefSpec {
        kind: "review",
        label: input.artifact_ref,
    })];
    let test_refs = vec![synthetic_ref(SyntheticRefSpec {
        kind: "tests",
        label: input.artifact_ref,
    })];
    let source_gate_refs = vec![synthetic_ref(SyntheticRefSpec {
        kind: "source-gate",
        label: input.artifact_ref,
    })];
    let policy_refs = vec![synthetic_ref(SyntheticRefSpec {
        kind: "policy",
        label: input.artifact_ref,
    })];
    let dependency_closure_ref = synthetic_ref(SyntheticRefSpec {
        kind: "dependency-closure",
        label: input.artifact_ref,
    });
    let builder_ref = synthetic_ref(SyntheticRefSpec {
        kind: "builder",
        label: "local-synthetic-reviewed",
    });
    debug_assert_eq!(source_refs.len(), 1);
    debug_assert!(!dependency_closure_ref.is_empty());
    record_value(&RecordInput {
        artifact_ref: input.artifact_ref,
        trust_state: crate::origin::TRUST_STATE_REVIEWED,
        source_refs: &source_refs,
        dependency_closure_ref: &dependency_closure_ref,
        toolchain_refs: &toolchain_refs,
        builder_ref: &builder_ref,
        review_refs: &review_refs,
        test_refs: &test_refs,
        source_gate_refs: &source_gate_refs,
        policy_refs: &policy_refs,
        build_record_refs: &[],
    })
}

/// `<provenance-synthetic-ref-v1 kind label>`'s ref.
pub fn synthetic_ref(spec: SyntheticRefSpec<'_>) -> String {
    let value = molten_preserves_core::build::record("provenance-synthetic-ref-v1", vec![
        molten_preserves_core::build::string(spec.kind),
        molten_preserves_core::build::string(spec.label),
    ]);
    molten_preserves_core::build::canonical_hash(&value)
}

pub fn build_record_value(input: &BuildRecordInput<'_>) -> Result<molten_preserves_core::model::PackedValue> {
    validate_ref(
        input.expected_artifact_ref,
        molten_preserves_core::view::FieldLabel("provenance expected artifact ref"),
    )?;
    validate_refs(input.source_refs, "provenance build source ref")?;
    validate_ref(
        input.dependency_closure_ref,
        molten_preserves_core::view::FieldLabel("provenance build dependency closure ref"),
    )?;
    validate_refs(input.toolchain_refs, "provenance build toolchain ref")?;
    validate_build_params(input.build_params)?;
    validate_ref(input.builder_ref, molten_preserves_core::view::FieldLabel("provenance build builder ref"))?;
    validate_refs(input.nix_derivation_refs, "provenance build nix derivation ref")?;
    validate_refs(input.policy_refs, "provenance build policy ref")?;
    validate_refs(input.evidence_refs, "provenance build evidence ref")?;
    debug_assert!(!input.expected_artifact_ref.is_empty());
    debug_assert!(!input.builder_ref.is_empty());
    Ok(molten_preserves_core::build::record("provenance-build-record-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::PROVENANCE_BUILD_RECORD_SCHEMA),
        tagged_string(molten_preserves_core::view::FieldLabel("expected-artifact"), input.expected_artifact_ref),
        tagged_refs("source", input.source_refs),
        tagged_string(molten_preserves_core::view::FieldLabel("dependency-closure"), input.dependency_closure_ref),
        tagged_refs("toolchain", input.toolchain_refs),
        molten_preserves_core::build::record("build-params", vec![build_params_sequence(input.build_params)]),
        tagged_string(molten_preserves_core::view::FieldLabel("builder"), input.builder_ref),
        tagged_refs("nix-derivations", input.nix_derivation_refs),
        tagged_refs("policy", input.policy_refs),
        tagged_refs("evidence", input.evidence_refs),
    ]))
}

pub(crate) fn receipt_value(input: &ReceiptValueInput<'_>) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("provenance-receipt-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::PROVENANCE_RECEIPT_SCHEMA),
        tagged_string(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_string(molten_preserves_core::view::FieldLabel("operation"), input.operation),
        tagged_string(molten_preserves_core::view::FieldLabel("profile"), input.profile),
        tagged_string(molten_preserves_core::view::FieldLabel("artifact"), input.artifact_ref),
        tagged_string(molten_preserves_core::view::FieldLabel("trust-state"), input.trust_state),
        molten_preserves_core::build::record("provenance", vec![molten_preserves_core::build::optional_ref_value(
            input.record_ref,
        )]),
        tagged_refs("diagnostics", input.diagnostics),
        molten_preserves_core::build::checks_value(&[
            ("hash-is-not-trust", "pass"),
            ("artifact-ref-bound", "pass"),
            ("trust-state-admitted", input.decision),
            (
                "reproducible-build-verification",
                if input.trust_state == crate::origin::TRUST_STATE_REPRODUCIBLE_VERIFIED {
                    input.decision
                } else {
                    "pass"
                },
            ),
            ("canonical-provenance-receipt", "pass"),
        ]),
        tagged_refs("build-verifications", input.build_verification_refs),
    ])
}

pub(crate) fn build_verify_receipt_value(
    input: &BuildVerifyReceiptValueInput<'_>,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("provenance-build-verify-receipt-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::PROVENANCE_BUILD_VERIFY_RECEIPT_SCHEMA),
        tagged_string(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_string(molten_preserves_core::view::FieldLabel("expected-artifact"), input.expected_artifact_ref),
        tagged_string(molten_preserves_core::view::FieldLabel("actual-artifact"), input.actual_artifact_ref),
        tagged_string(molten_preserves_core::view::FieldLabel("build-record"), input.build_record_ref),
        tagged_refs("diagnostics", input.diagnostics),
        molten_preserves_core::build::checks_value(&[
            ("build-record-bound", "pass"),
            ("expected-artifact-bound", "pass"),
            ("actual-artifact-bound", "pass"),
            ("artifact-match", input.decision),
            ("canonical-build-verify-receipt", "pass"),
        ]),
        molten_preserves_core::build::record("boundary", vec![molten_preserves_core::build::sequence(
            [
                "authority",
                "policy",
                "resource",
                "transport",
                "execution",
                "source-gate",
            ]
            .iter()
            .map(|grant| tagged_string(molten_preserves_core::view::FieldLabel("does-not-grant"), grant))
            .collect(),
        )]),
    ])
}

fn build_params_sequence(params: &[BuildParam]) -> molten_preserves_core::model::PackedValue {
    let mut sorted = params.to_vec();
    sorted.sort();
    molten_preserves_core::build::sequence(
        sorted
            .iter()
            .map(|param| {
                molten_preserves_core::build::record("build-param", vec![
                    molten_preserves_core::build::string(&param.key),
                    molten_preserves_core::build::string(&param.value),
                ])
            })
            .collect(),
    )
}
