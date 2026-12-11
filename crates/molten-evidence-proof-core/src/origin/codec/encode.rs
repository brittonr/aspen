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

/// `<label value>` with a string field.
fn tagged_string(label: &str, value: &str) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![molten_preserves_core::build::string(value)])
}

/// `<label [ref ...]>`.
fn tagged_refs(label: &str, refs: &[String]) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![molten_preserves_core::build::refs_sequence(refs)])
}

// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn record_value(input: &RecordInput<'_>) -> Result<molten_preserves_core::model::PackedValue> {
    validate_ref(input.artifact_ref, "provenance artifact ref")?;
    validate_trust_state(input.trust_state)?;
    validate_refs(input.source_refs, "provenance source ref")?;
    validate_ref(input.dependency_closure_ref, "provenance dependency closure ref")?;
    validate_refs(input.toolchain_refs, "provenance toolchain ref")?;
    validate_ref(input.builder_ref, "provenance builder ref")?;
    validate_refs(input.review_refs, "provenance review ref")?;
    validate_refs(input.test_refs, "provenance test ref")?;
    validate_refs(input.source_gate_refs, "provenance source-gate ref")?;
    validate_refs(input.policy_refs, "provenance policy ref")?;
    validate_refs(input.build_record_refs, "provenance build record ref")?;
    Ok(molten_preserves_core::build::record("provenance-record-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::PROVENANCE_RECORD_SCHEMA),
        tagged_string("artifact", input.artifact_ref),
        tagged_string("trust-state", input.trust_state),
        tagged_refs("source", input.source_refs),
        tagged_string("dependency-closure", input.dependency_closure_ref),
        tagged_refs("toolchain", input.toolchain_refs),
        tagged_string("builder", input.builder_ref),
        tagged_refs("review", input.review_refs),
        tagged_refs("tests", input.test_refs),
        tagged_refs("source-gates", input.source_gate_refs),
        tagged_refs("policy", input.policy_refs),
        tagged_refs("build-records", input.build_record_refs),
    ]))
}

/// A reviewed record whose refs are derived from `artifact_ref`; `toolchain_version` names the
/// toolchain the shell was built with.
pub fn synthetic_reviewed_record(
    artifact_ref: &str,
    toolchain_version: &str,
) -> Result<molten_preserves_core::model::PackedValue> {
    let source_refs = vec![synthetic_ref("source", artifact_ref)];
    let toolchain_refs = vec![synthetic_ref("toolchain", toolchain_version)];
    let review_refs = vec![synthetic_ref("review", artifact_ref)];
    let test_refs = vec![synthetic_ref("tests", artifact_ref)];
    let source_gate_refs = vec![synthetic_ref("source-gate", artifact_ref)];
    let policy_refs = vec![synthetic_ref("policy", artifact_ref)];
    let dependency_closure_ref = synthetic_ref("dependency-closure", artifact_ref);
    let builder_ref = synthetic_ref("builder", "local-synthetic-reviewed");
    record_value(&RecordInput {
        artifact_ref,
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
pub fn synthetic_ref(kind: &str, label: &str) -> String {
    let value = molten_preserves_core::build::record("provenance-synthetic-ref-v1", vec![
        molten_preserves_core::build::string(kind),
        molten_preserves_core::build::string(label),
    ]);
    molten_preserves_core::build::canonical_hash(&value)
}

pub fn build_record_value(input: &BuildRecordInput<'_>) -> Result<molten_preserves_core::model::PackedValue> {
    validate_ref(input.expected_artifact_ref, "provenance expected artifact ref")?;
    validate_refs(input.source_refs, "provenance build source ref")?;
    validate_ref(input.dependency_closure_ref, "provenance build dependency closure ref")?;
    validate_refs(input.toolchain_refs, "provenance build toolchain ref")?;
    validate_build_params(input.build_params)?;
    validate_ref(input.builder_ref, "provenance build builder ref")?;
    validate_refs(input.nix_derivation_refs, "provenance build nix derivation ref")?;
    validate_refs(input.policy_refs, "provenance build policy ref")?;
    validate_refs(input.evidence_refs, "provenance build evidence ref")?;
    Ok(molten_preserves_core::build::record("provenance-build-record-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::PROVENANCE_BUILD_RECORD_SCHEMA),
        tagged_string("expected-artifact", input.expected_artifact_ref),
        tagged_refs("source", input.source_refs),
        tagged_string("dependency-closure", input.dependency_closure_ref),
        tagged_refs("toolchain", input.toolchain_refs),
        molten_preserves_core::build::record("build-params", vec![build_params_sequence(input.build_params)]),
        tagged_string("builder", input.builder_ref),
        tagged_refs("nix-derivations", input.nix_derivation_refs),
        tagged_refs("policy", input.policy_refs),
        tagged_refs("evidence", input.evidence_refs),
    ]))
}

pub(crate) fn receipt_value(input: &ReceiptValueInput<'_>) -> molten_preserves_core::model::PackedValue {
    let reproducible_check = if input.trust_state == crate::origin::TRUST_STATE_REPRODUCIBLE_VERIFIED {
        input.decision
    } else {
        "pass"
    };
    molten_preserves_core::build::record("provenance-receipt-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::PROVENANCE_RECEIPT_SCHEMA),
        tagged_string("decision", input.decision),
        tagged_string("operation", input.operation),
        tagged_string("profile", input.profile),
        tagged_string("artifact", input.artifact_ref),
        tagged_string("trust-state", input.trust_state),
        molten_preserves_core::build::record("provenance", vec![molten_preserves_core::build::optional_ref_value(
            input.record_ref,
        )]),
        tagged_refs("diagnostics", input.diagnostics),
        molten_preserves_core::build::checks_value(&[
            ("hash-is-not-trust", "pass"),
            ("artifact-ref-bound", "pass"),
            ("trust-state-admitted", input.decision),
            ("reproducible-build-verification", reproducible_check),
            ("canonical-provenance-receipt", "pass"),
        ]),
        tagged_refs("build-verifications", input.build_verification_refs),
    ])
}

pub(crate) fn build_verify_receipt_value(
    input: &BuildVerifyReceiptValueInput<'_>,
) -> molten_preserves_core::model::PackedValue {
    let boundary = [
        "authority",
        "policy",
        "resource",
        "transport",
        "execution",
        "source-gate",
    ]
    .iter()
    .map(|grant| tagged_string("does-not-grant", grant))
    .collect();
    molten_preserves_core::build::record("provenance-build-verify-receipt-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::PROVENANCE_BUILD_VERIFY_RECEIPT_SCHEMA),
        tagged_string("decision", input.decision),
        tagged_string("expected-artifact", input.expected_artifact_ref),
        tagged_string("actual-artifact", input.actual_artifact_ref),
        tagged_string("build-record", input.build_record_ref),
        tagged_refs("diagnostics", input.diagnostics),
        molten_preserves_core::build::checks_value(&[
            ("build-record-bound", "pass"),
            ("expected-artifact-bound", "pass"),
            ("actual-artifact-bound", "pass"),
            ("artifact-match", input.decision),
            ("canonical-build-verify-receipt", "pass"),
        ]),
        molten_preserves_core::build::record("boundary", vec![molten_preserves_core::build::sequence(boundary)]),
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
