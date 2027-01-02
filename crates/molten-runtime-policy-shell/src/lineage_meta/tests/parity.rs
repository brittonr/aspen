//! Byte parity of the kernel's provenance build record, build-verify receipt and provenance receipt
//! with the values the shell built with the rail's `IOValue` builders before the extraction. Each
//! `rail_*` builder transcribes the shell encoder at `bf7851dcd`.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::*;

fn refs(values: &[String]) -> IoValue {
    sequence(values.iter().map(string).collect())
}

struct CheckState<'a>(&'a str);

fn check(name: &str, state: CheckState<'_>) -> IoValue {
    record("check", vec![string(name), string(state.0)])
}

fn assert_same_bytes(kernel: &IoValue, rail: &IoValue) {
    assert_eq!(
        molten_preserves_shell::canonical_bytes(kernel).expect("kernel bytes"),
        molten_preserves_shell::canonical_bytes(rail).expect("rail bytes")
    );
}

fn rail_build_record(input: &BuildRecordInput<'_>) -> IoValue {
    let mut params = input.build_params.to_vec();
    params.sort();
    let param = |param: &BuildParam| record("build-param", vec![string(&param.key), string(&param.value)]);
    record("provenance-build-record-v1", vec![
        string(molten_preserves_shell::PROVENANCE_BUILD_RECORD_SCHEMA),
        record("expected-artifact", vec![string(input.expected_artifact_ref)]),
        record("source", vec![refs(input.source_refs)]),
        record("dependency-closure", vec![string(input.dependency_closure_ref)]),
        record("toolchain", vec![refs(input.toolchain_refs)]),
        record("build-params", vec![sequence(params.iter().map(param).collect())]),
        record("builder", vec![string(input.builder_ref)]),
        record("nix-derivations", vec![refs(input.nix_derivation_refs)]),
        record("policy", vec![refs(input.policy_refs)]),
        record("evidence", vec![refs(input.evidence_refs)]),
    ])
}

#[test]
fn provenance_build_record_bytes_match_the_rail_encoding() {
    let reference = |kind: &str| synthetic_ref(RefKind(kind), "parity").expect("ref");
    let (sources, toolchains, nix, policies) =
        (vec![reference("source")], vec![reference("toolchain")], vec![reference("nix")], vec![reference(
            "policy",
        )]);
    let params = [("target", "x86_64-linux"), ("profile", "release")].map(|(key, value)| BuildParam {
        key: key.to_string(),
        value: value.to_string(),
    });
    let input = BuildRecordInput {
        expected_artifact_ref: &reference("artifact"),
        source_refs: &sources,
        dependency_closure_ref: &reference("deps"),
        toolchain_refs: &toolchains,
        build_params: &params,
        builder_ref: &reference("builder"),
        nix_derivation_refs: &nix,
        policy_refs: &policies,
        evidence_refs: &[],
    };
    let kernel = build_record_value(&input).expect("build record");
    assert_same_bytes(&kernel, &rail_build_record(&input));
}

fn rail_build_verify_receipt(decision: &str, verification: &BuildVerification, diagnostics: &[String]) -> IoValue {
    debug_assert!(!decision.is_empty());
    debug_assert!(!verification.build_record_ref.is_empty());
    let boundary = [
        "authority",
        "policy",
        "resource",
        "transport",
        "execution",
        "source-gate",
    ]
    .map(|grant| record("does-not-grant", vec![string(grant)]));
    record("provenance-build-verify-receipt-v1", vec![
        string(molten_preserves_shell::PROVENANCE_BUILD_VERIFY_RECEIPT_SCHEMA),
        record("decision", vec![string(decision)]),
        record("expected-artifact", vec![string(&verification.expected_artifact_ref)]),
        record("actual-artifact", vec![string(&verification.actual_artifact_ref)]),
        record("build-record", vec![string(&verification.build_record_ref)]),
        record("diagnostics", vec![refs(diagnostics)]),
        record("checks", vec![sequence(vec![
            check("build-record-bound", CheckState("pass")),
            check("expected-artifact-bound", CheckState("pass")),
            check("actual-artifact-bound", CheckState("pass")),
            check("artifact-match", CheckState(decision)),
            check("canonical-build-verify-receipt", CheckState("pass")),
        ])]),
        record("boundary", vec![sequence(boundary.to_vec())]),
    ])
}

#[test]
fn provenance_build_verify_receipt_bytes_match_the_rail_encoding() {
    let case = super::evaluation::seed();
    let build_record_ref = canonical_hash(&case.build_record).expect("build record ref");
    let pass = verify_build(&BuildVerificationInput {
        build_record_value: &case.build_record,
        actual_artifact_ref: &case.artifact_ref,
        prior_diagnostics: &[],
    })
    .expect("verify pass");
    assert_eq!(pass.build_record_ref, build_record_ref);
    let rail = rail_build_verify_receipt("pass", &pass, &[]);
    assert_same_bytes(&pass.receipt_value, &rail);
    assert_eq!(pass.receipt_ref, canonical_hash(&rail).expect("rail ref"));

    let actual = synthetic_ref(RefKind("artifact"), "other").expect("actual ref");
    let prior = vec!["prior build failure".to_string()];
    let deny = verify_build(&BuildVerificationInput {
        build_record_value: &case.build_record,
        actual_artifact_ref: &actual,
        prior_diagnostics: &prior,
    })
    .expect("verify deny");
    let mismatch = format!("build artifact mismatch: expected {}, got {actual}", case.artifact_ref);
    let rail = rail_build_verify_receipt("deny", &deny, &[prior[0].clone(), mismatch]);
    assert_same_bytes(&deny.receipt_value, &rail);
}

struct ReceiptFields<'a> {
    decision: &'a str,
    artifact_ref: &'a str,
    trust_state: &'a str,
    record_ref: &'a str,
    build_verification_refs: &'a [String],
    diagnostics: &'a [String],
}

fn rail_receipt(operation: &str, fields: &ReceiptFields<'_>) -> IoValue {
    debug_assert!(!operation.is_empty());
    debug_assert!(!fields.artifact_ref.is_empty());
    let reproducible_check = if fields.trust_state == TRUST_STATE_REPRODUCIBLE_VERIFIED {
        fields.decision
    } else {
        "pass"
    };
    record("provenance-receipt-v1", vec![
        string(molten_preserves_shell::PROVENANCE_RECEIPT_SCHEMA),
        record("decision", vec![string(fields.decision)]),
        record("operation", vec![string(operation)]),
        record("profile", vec![string("node-control")]),
        record("artifact", vec![string(fields.artifact_ref)]),
        record("trust-state", vec![string(fields.trust_state)]),
        record("provenance", vec![record("some", vec![string(fields.record_ref)])]),
        record("diagnostics", vec![refs(fields.diagnostics)]),
        record("checks", vec![sequence(vec![
            check("hash-is-not-trust", CheckState("pass")),
            check("artifact-ref-bound", CheckState("pass")),
            check("trust-state-admitted", CheckState(fields.decision)),
            check("reproducible-build-verification", CheckState(reproducible_check)),
            check("canonical-provenance-receipt", CheckState("pass")),
        ])]),
        record("build-verifications", vec![refs(fields.build_verification_refs)]),
    ])
}

fn evaluated(
    operation: &str,
    case: &super::evaluation::Case,
    verifications: &[IoValue],
    prior: &[String],
) -> Evaluation {
    evaluate(&EvaluationInput {
        operation,
        profile: "node-control",
        artifact_ref: &case.artifact_ref,
        provenance_values: std::slice::from_ref(&case.provenance),
        build_verification_values: verifications,
        prior_diagnostics: prior,
    })
    .expect("evaluate")
}

#[test]
fn provenance_receipt_bytes_match_the_rail_encoding() {
    let mut case = super::evaluation::seed();
    let verification = verify_build(&BuildVerificationInput {
        build_record_value: &case.build_record,
        actual_artifact_ref: &case.artifact_ref,
        prior_diagnostics: &[],
    })
    .expect("verify build");
    let operation = molten_evidence_proof_core::origin::OPERATION_INSTALL_PRODUCTION_EXECUTABLE;
    let verified = [verification.receipt_value];
    for (decision, prior) in [
        ("pass", Vec::new()),
        ("deny", vec!["prior admission failure".to_string()]),
    ] {
        let evaluation = evaluated(operation, &case, &verified, &prior);
        let rail = rail_receipt(operation, &ReceiptFields {
            decision,
            artifact_ref: &case.artifact_ref,
            trust_state: TRUST_STATE_REPRODUCIBLE_VERIFIED,
            record_ref: &canonical_hash(&case.provenance).expect("record ref"),
            build_verification_refs: std::slice::from_ref(&verification.receipt_ref),
            diagnostics: &prior,
        });
        assert_same_bytes(&evaluation.receipt_value, &rail);
        assert_eq!(evaluation.receipt_ref, canonical_hash(&rail).expect("rail ref"));
    }
    case.provenance = synthetic_reviewed_record(&case.artifact_ref).expect("reviewed record");
    let prior = vec!["prior admission failure".to_string()];
    let evaluation = evaluated("install", &case, &[], &prior);
    assert_same_bytes(
        &evaluation.receipt_value,
        &rail_receipt("install", &ReceiptFields {
            decision: "deny",
            artifact_ref: &case.artifact_ref,
            trust_state: TRUST_STATE_REVIEWED,
            record_ref: &canonical_hash(&case.provenance).expect("record ref"),
            build_verification_refs: &[],
            diagnostics: &prior,
        }),
    );
}
