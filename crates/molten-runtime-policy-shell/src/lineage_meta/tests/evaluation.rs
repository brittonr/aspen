use super::*;

#[test]
fn sandbox_only_is_local_test_only_and_hash_identity_is_not_trust() {
    let artifact_ref = synthetic_ref(RefKind("artifact"), "sandbox").expect("artifact ref");
    let source_refs = vec![synthetic_ref(RefKind("source"), "sandbox").expect("source ref")];
    let toolchain_refs = vec![synthetic_ref(RefKind("toolchain"), "sandbox").expect("toolchain ref")];
    let dependency_ref = synthetic_ref(RefKind("deps"), "sandbox").expect("deps ref");
    let builder_ref = synthetic_ref(RefKind("builder"), "sandbox").expect("builder ref");
    let record = record_value(&RecordInput {
        artifact_ref: &artifact_ref,
        trust_state: TRUST_STATE_SANDBOX_ONLY,
        source_refs: &source_refs,
        dependency_closure_ref: &dependency_ref,
        toolchain_refs: &toolchain_refs,
        builder_ref: &builder_ref,
        review_refs: &[],
        test_refs: &[],
        source_gate_refs: &[],
        policy_refs: &[],
        build_record_refs: &[],
    })
    .expect("sandbox record");
    let node = evaluate(&EvaluationInput {
        operation: "run",
        profile: "node-control",
        artifact_ref: &artifact_ref,
        provenance_values: std::slice::from_ref(&record),
        build_verification_values: &[],
        prior_diagnostics: &[],
    })
    .expect("node deny");
    assert_eq!(node.decision, "deny");
    let local = evaluate(&EvaluationInput {
        operation: "run",
        profile: "local-test",
        artifact_ref: &artifact_ref,
        provenance_values: &[record],
        build_verification_values: &[],
        prior_diagnostics: &[],
    })
    .expect("local pass");
    assert_eq!(local.decision, "pass");
}

pub(super) struct Case {
    pub(super) artifact_ref: String,
    pub(super) source_refs: Vec<String>,
    pub(super) dependency_ref: String,
    pub(super) toolchain_refs: Vec<String>,
    pub(super) builder_ref: String,
    pub(super) build_record: IoValue,
    pub(super) provenance: IoValue,
}

pub(super) fn seed() -> Case {
    let artifact_ref = synthetic_ref(RefKind("artifact"), "reproducible").expect("artifact ref");
    let source_refs = vec![synthetic_ref(RefKind("source"), "reproducible").expect("source ref")];
    let toolchain_refs = vec![synthetic_ref(RefKind("toolchain"), "reproducible").expect("toolchain ref")];
    let dependency_ref = synthetic_ref(RefKind("deps"), "reproducible").expect("deps ref");
    let builder_ref = synthetic_ref(RefKind("builder"), "reproducible").expect("builder ref");
    let build_record = build_record_value(&BuildRecordInput {
        expected_artifact_ref: &artifact_ref,
        source_refs: &source_refs,
        dependency_closure_ref: &dependency_ref,
        toolchain_refs: &toolchain_refs,
        build_params: &[],
        builder_ref: &builder_ref,
        nix_derivation_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("build record");
    let build_record_refs = vec![canonical_hash(&build_record).expect("build record ref")];
    let provenance = record_value(&RecordInput {
        artifact_ref: &artifact_ref,
        trust_state: TRUST_STATE_REPRODUCIBLE_VERIFIED,
        source_refs: &source_refs,
        dependency_closure_ref: &dependency_ref,
        toolchain_refs: &toolchain_refs,
        builder_ref: &builder_ref,
        review_refs: &[],
        test_refs: &[],
        source_gate_refs: &[],
        policy_refs: &[],
        build_record_refs: &build_record_refs,
    })
    .expect("reproducible provenance");
    let case = Case {
        artifact_ref,
        source_refs,
        dependency_ref,
        toolchain_refs,
        builder_ref,
        build_record,
        provenance,
    };
    debug_assert!(!case.source_refs.is_empty());
    debug_assert!(!case.toolchain_refs.is_empty());
    case
}

pub(super) fn wrong_value(case: &Case) -> IoValue {
    let wrong_record_refs = vec![synthetic_ref(RefKind("build-record"), "wrong").expect("wrong build record ref")];
    record_value(&RecordInput {
        artifact_ref: &case.artifact_ref,
        trust_state: TRUST_STATE_REPRODUCIBLE_VERIFIED,
        source_refs: &case.source_refs,
        dependency_closure_ref: &case.dependency_ref,
        toolchain_refs: &case.toolchain_refs,
        builder_ref: &case.builder_ref,
        review_refs: &[],
        test_refs: &[],
        source_gate_refs: &[],
        policy_refs: &[],
        build_record_refs: &wrong_record_refs,
    })
    .expect("wrong binding provenance")
}

pub(super) fn assert_missing(case: &Case) {
    // r[verify molten.provenance_state_proof.build_verification_binding]
    let receipt = evaluate(&EvaluationInput {
        operation: "install",
        profile: "node-control",
        artifact_ref: &case.artifact_ref,
        provenance_values: std::slice::from_ref(&case.provenance),
        build_verification_values: &[],
        prior_diagnostics: &[],
    })
    .expect("missing build verification denies");
    assert_eq!(receipt.decision, "deny");
    assert!(
        receipt
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.contains("requires a passing build verification"))
    );
}

pub(super) fn assert_match(case: &Case) -> BuildVerification {
    // r[verify molten.provenance_state_proof.profile_thresholds]
    // r[verify molten.provenance_state_proof.build_verification_binding]
    let verification = verify_build(&BuildVerificationInput {
        build_record_value: &case.build_record,
        actual_artifact_ref: &case.artifact_ref,
        prior_diagnostics: &[],
    })
    .expect("verify reproducible build");
    let pass = evaluate(&EvaluationInput {
        operation: molten_evidence_proof_core::origin::OPERATION_INSTALL_PRODUCTION_EXECUTABLE,
        profile: "node-control",
        artifact_ref: &case.artifact_ref,
        provenance_values: std::slice::from_ref(&case.provenance),
        build_verification_values: std::slice::from_ref(&verification.receipt_value),
        prior_diagnostics: &[],
    })
    .expect("matching build verification passes");
    assert_eq!(pass.decision, "pass");
    let parsed_record = parse_record(&case.provenance).expect("parse provenance");
    let parsed_receipt = parse_build_verification_receipt(&verification.receipt_value).expect("parse receipt");
    let binding = evaluate_build_verification_binding(&parsed_record, &case.artifact_ref, &[parsed_receipt]);
    assert!(binding.is_bound);
    assert_eq!(binding.provenance_record_ref, parsed_record.record_ref);
    assert_eq!(binding.matched_build_record_ref, Some(verification.build_record_ref.clone()));
    verification
}

pub(super) fn assert_wrong_artifact(case: &Case) {
    // r[verify molten.provenance_state_proof.build_verification_binding]
    let wrong_artifact_ref =
        synthetic_ref(RefKind("artifact"), "wrong-verification-target").expect("wrong artifact ref");
    let wrong_artifact = verify_build(&BuildVerificationInput {
        build_record_value: &case.build_record,
        actual_artifact_ref: &wrong_artifact_ref,
        prior_diagnostics: &[],
    })
    .expect("verify wrong artifact");
    let eval = evaluate(&EvaluationInput {
        operation: molten_evidence_proof_core::origin::OPERATION_INSTALL_PRODUCTION_EXECUTABLE,
        profile: "node-control",
        artifact_ref: &case.artifact_ref,
        provenance_values: std::slice::from_ref(&case.provenance),
        build_verification_values: std::slice::from_ref(&wrong_artifact.receipt_value),
        prior_diagnostics: &[],
    })
    .expect("wrong artifact verification denies");
    assert_eq!(eval.decision, "deny");
    assert!(eval.diagnostics.iter().any(|diagnostic| diagnostic.contains("decision is deny")));
    assert!(eval.diagnostics.iter().any(|diagnostic| diagnostic.contains("does not match artifact")));
}
