//! Root integration tests for `crate::lineage_meta` verifying ledger artifact-kind classification.
//! Pure provenance admission, parity, profile, and binding tests live in
//! `molten-runtime-policy-shell`.

use crate::lineage_meta::*;

fn synthetic_ref(spec: molten_evidence_proof_core::origin::SyntheticRefSpec<'_>) -> crate::failures::Result<String> {
    Ok(molten_evidence_proof_core::origin::synthetic_ref(spec))
}

#[test]
fn reviewed_provenance_passes_node_control_and_wrong_artifact_denies() {
    let artifact_ref = synthetic_ref(molten_evidence_proof_core::origin::SyntheticRefSpec {
        kind: "artifact",
        label: "reviewed",
    })
    .expect("artifact ref");
    let record = synthetic_reviewed_record(&artifact_ref).expect("record");
    let pass = evaluate(&EvaluationInput {
        operation: "install",
        profile: "node-control",
        artifact_ref: &artifact_ref,
        provenance_values: std::slice::from_ref(&record),
        build_verification_values: &[],
        prior_diagnostics: &[],
    })
    .expect("evaluate pass");
    assert_eq!(pass.decision, "pass");
    assert_eq!(crate::journal::artifact_kind(&pass.receipt_value), "provenance-receipt");
    let wrong_ref = synthetic_ref(molten_evidence_proof_core::origin::SyntheticRefSpec {
        kind: "artifact",
        label: "wrong",
    })
    .expect("wrong ref");
    let denied = evaluate(&EvaluationInput {
        operation: "install",
        profile: "node-control",
        artifact_ref: &wrong_ref,
        provenance_values: &[record],
        build_verification_values: &[],
        prior_diagnostics: &[],
    })
    .expect("evaluate deny");
    assert_eq!(denied.decision, "deny");
    assert!(denied.diagnostics.iter().any(|diagnostic| diagnostic.contains("no provenance")));
}

#[test]
fn build_record_verification_passes_and_mismatch_denies() {
    let expected_ref = synthetic_ref(molten_evidence_proof_core::origin::SyntheticRefSpec {
        kind: "artifact",
        label: "expected-build",
    })
    .expect("expected ref");
    let actual_ref = synthetic_ref(molten_evidence_proof_core::origin::SyntheticRefSpec {
        kind: "artifact",
        label: "actual-build",
    })
    .expect("actual ref");
    let source_refs = vec![
        synthetic_ref(molten_evidence_proof_core::origin::SyntheticRefSpec {
            kind: "source",
            label: "build",
        })
        .expect("source ref"),
    ];
    let toolchain_refs = vec![
        synthetic_ref(molten_evidence_proof_core::origin::SyntheticRefSpec {
            kind: "toolchain",
            label: "rust",
        })
        .expect("toolchain ref"),
    ];
    let dependency_ref = synthetic_ref(molten_evidence_proof_core::origin::SyntheticRefSpec {
        kind: "deps",
        label: "build",
    })
    .expect("deps ref");
    let builder_ref = synthetic_ref(molten_evidence_proof_core::origin::SyntheticRefSpec {
        kind: "builder",
        label: "nix",
    })
    .expect("builder ref");
    let nix_refs = vec![
        synthetic_ref(molten_evidence_proof_core::origin::SyntheticRefSpec {
            kind: "nix-derivation",
            label: "build",
        })
        .expect("nix ref"),
    ];
    let policy_refs = vec![
        synthetic_ref(molten_evidence_proof_core::origin::SyntheticRefSpec {
            kind: "policy",
            label: "build",
        })
        .expect("policy ref"),
    ];
    let evidence_refs = vec![
        synthetic_ref(molten_evidence_proof_core::origin::SyntheticRefSpec {
            kind: "octet",
            label: "build",
        })
        .expect("evidence ref"),
    ];
    let params = vec![
        BuildParam {
            key: "target".to_string(),
            value: "x86_64-linux".to_string(),
        },
        BuildParam {
            key: "profile".to_string(),
            value: "release".to_string(),
        },
    ];
    let value = build_record_value(&BuildRecordInput {
        expected_artifact_ref: &expected_ref,
        source_refs: &source_refs,
        dependency_closure_ref: &dependency_ref,
        toolchain_refs: &toolchain_refs,
        build_params: &params,
        builder_ref: &builder_ref,
        nix_derivation_refs: &nix_refs,
        policy_refs: &policy_refs,
        evidence_refs: &evidence_refs,
    })
    .expect("build record");
    let record = parse_build_record(&value).expect("parse build record");
    assert_eq!(record.expected_artifact_ref, expected_ref);
    assert_eq!(record.build_params.len(), 2);
    assert_eq!(crate::journal::artifact_kind(&value), "provenance-build-record");

    let pass = verify_build(&BuildVerificationInput {
        build_record_value: &value,
        actual_artifact_ref: &expected_ref,
        prior_diagnostics: &[],
    })
    .expect("verify pass");
    assert_eq!(pass.decision, "pass");
    assert_eq!(crate::journal::artifact_kind(&pass.receipt_value), "provenance-build-verify-receipt");

    let deny = verify_build(&BuildVerificationInput {
        build_record_value: &value,
        actual_artifact_ref: &actual_ref,
        prior_diagnostics: &[],
    })
    .expect("verify deny");
    assert_eq!(deny.decision, "deny");
    assert!(deny.diagnostics.iter().any(|diagnostic| diagnostic.contains("build artifact mismatch")));
}
