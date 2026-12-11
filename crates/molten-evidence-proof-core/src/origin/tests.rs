// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn artifact(label: &str) -> String {
    synthetic_ref("artifact", label)
}

fn reviewed(label: &str) -> molten_preserves_core::model::PackedValue {
    synthetic_reviewed_record(&artifact(label), "0.1.0").expect("reviewed record")
}

fn evaluation(
    operation: &str,
    profile: &str,
    label: &str,
    records: &[molten_preserves_core::model::PackedValue],
    builds: &[molten_preserves_core::model::PackedValue],
) -> Evaluation {
    evaluate(&EvaluationInput {
        operation,
        profile,
        artifact_ref: &artifact(label),
        provenance_values: records,
        build_verification_values: builds,
        prior_diagnostics: &[],
    })
    .expect("evaluate")
}

fn build_record(label: &str) -> molten_preserves_core::model::PackedValue {
    let refs = vec![synthetic_ref("source", label)];
    build_record_value(&BuildRecordInput {
        expected_artifact_ref: &artifact(label),
        source_refs: &refs,
        dependency_closure_ref: &synthetic_ref("closure", label),
        toolchain_refs: &refs,
        build_params: &[BuildParam {
            key: "profile".to_owned(),
            value: "release".to_owned(),
        }],
        builder_ref: &synthetic_ref("builder", label),
        nix_derivation_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("build record")
}

#[test]
fn reviewed_record_admits_node_control_and_denies_other_artifacts() {
    let records = [reviewed("app")];
    let pass = evaluation("run", PROFILE_NODE_CONTROL, "app", &records, &[]);
    assert_eq!(pass.decision, "pass");
    assert_eq!(pass.receipt_ref, molten_preserves_core::build::canonical_hash(&pass.receipt_value));
    let wrong = evaluation("run", PROFILE_NODE_CONTROL, "other", &records, &[]);
    assert_eq!(wrong.decision, "deny");
    assert_eq!(wrong.diagnostics, vec![format!("no provenance record matches artifact {}", artifact("other"))]);
    let missing = evaluation("run", PROFILE_NODE_CONTROL, "app", &[], &[]);
    assert_eq!(missing.diagnostics, vec![format!("missing provenance evidence for {}", artifact("app"))]);
}

#[test]
fn strong_operations_need_reproducible_verified_records() {
    let records = [reviewed("app")];
    let denied = evaluation(OPERATION_INSTALL_PRODUCTION_EXECUTABLE, PROFILE_NODE_CONTROL, "app", &records, &[]);
    assert_eq!(denied.decision, "deny");
    assert!(denied.diagnostics[0].contains("requires stronger provenance than reviewed"));
    let threshold = operation_profile_threshold(OPERATION_REMOTE_SYNC_EXECUTE, PROFILE_LOCAL_TEST);
    assert_eq!(threshold.minimum_trust_state, TRUST_STATE_REPRODUCIBLE_VERIFIED);
    assert!(threshold.reproducible_build_verification_required);
    assert_eq!(operation_profile_threshold("run", PROFILE_LOCAL_TEST).minimum_trust_state, TRUST_STATE_SANDBOX_ONLY);
}

#[test]
fn build_verification_passes_on_match_and_denies_on_mismatch() {
    let record = build_record("app");
    let pass = verify_build(&BuildVerificationInput {
        build_record_value: &record,
        actual_artifact_ref: &artifact("app"),
        prior_diagnostics: &[],
    })
    .expect("verify build");
    assert_eq!(pass.decision, "pass");
    let parsed = parse_build_verification_receipt(&pass.receipt_value).expect("parse receipt");
    assert_eq!(parsed.receipt_ref, pass.receipt_ref);
    let mismatch = verify_build(&BuildVerificationInput {
        build_record_value: &record,
        actual_artifact_ref: &artifact("other"),
        prior_diagnostics: &[],
    })
    .expect("verify mismatch");
    assert_eq!(mismatch.decision, "deny");
    assert!(summary(&record).expect("summary").starts_with("provenance build record expected_artifact="));
}

#[test]
fn malformed_values_are_refused_with_shell_diagnostics() {
    let bad_ref = record_value(&RecordInput {
        artifact_ref: "sha256:nope",
        trust_state: TRUST_STATE_REVIEWED,
        source_refs: &[],
        dependency_closure_ref: "",
        toolchain_refs: &[],
        builder_ref: "",
        review_refs: &[],
        test_refs: &[],
        source_gate_refs: &[],
        policy_refs: &[],
        build_record_refs: &[],
    });
    assert_eq!(
        bad_ref,
        Err(EvidenceError::invalid(
            "invalid provenance artifact ref: expected canonical content ref: invalid harness artifact: content ref must start with blake3:, got sha256:nope"
        ))
    );
    let malformed =
        evaluation("run", PROFILE_NODE_CONTROL, "app", &[molten_preserves_core::model::PackedValue::string("x")], &[]);
    assert_eq!(
        malformed.diagnostics[0],
        "malformed provenance record: invalid harness artifact: expected <provenance-record-v1 ...>"
    );
    assert_eq!(
        summary(&molten_preserves_core::model::PackedValue::string("x")),
        Err(EvidenceError::invalid("unsupported provenance artifact"))
    );
}

#[test]
fn evidence_only_boundary_requires_every_gate() {
    let receipt = vec![artifact("receipt")];
    let gate = vec![artifact("gate")];
    let all = EvidenceOnlyBoundaryInput {
        operation: "run",
        provenance_receipt_refs: &receipt,
        authority_refs: &gate,
        policy_refs: &gate,
        resource_refs: &gate,
        source_gate_refs: &gate,
        transport_refs: &gate,
        retention_refs: &gate,
        execution_refs: &gate,
    };
    assert_eq!(evaluate_evidence_only_boundary(&all).expect("boundary").decision, "pass");
    let no_authority = EvidenceOnlyBoundaryInput {
        authority_refs: &[],
        ..all
    };
    let denied = evaluate_evidence_only_boundary(&no_authority).expect("boundary");
    assert_eq!(denied.decision, "deny");
    assert!(denied.diagnostics[0].ends_with("do not grant authority trust"));
}
