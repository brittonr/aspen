//! Byte parity of the kernel's aggregate proof manifest, layered proof manifest and deny-path
//! matrix with the values the shell built with the rail's `IOValue` builders before the extraction.
//! Each `rail_*` builder transcribes the shell encoder at `bf7851dcd`.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::manifests::*;
use super::*;

fn caveats(lines: [&str; 2]) -> IoValue {
    record("caveats", vec![sequence(lines.map(string).to_vec())])
}

fn rail_aggregate(manifest: &AggregateManifest, required: &[String]) -> IoValue {
    record("aggregate-proof-manifest-v1", vec![
        string("molten.testing.aggregate-proof-manifest.v1"),
        record("decision", vec![string(&manifest.decision)]),
        record("manifest-id", vec![string(&manifest.manifest_id)]),
        record("subject", vec![string(&manifest.subject_ref)]),
        record("required", vec![strings(required)]),
        record("obligations", vec![sequence(
            manifest
                .obligations
                .iter()
                .map(|obligation| {
                    record("obligation", vec![
                        record("id", vec![string(&obligation.id)]),
                        record("class", vec![string(&obligation.class)]),
                        record("subject", vec![string(&obligation.subject_ref)]),
                        record("prerequisites", vec![strings(&obligation.prerequisite_refs)]),
                        record("receipts", vec![strings(&obligation.receipt_refs)]),
                        record("decision", vec![string(&obligation.decision)]),
                        record("requirements", vec![strings(&obligation.requirement_ids)]),
                        record("coverage-kind", vec![optional(obligation.coverage_kind.as_deref())]),
                        record("caveats", vec![strings(&obligation.caveats)]),
                    ])
                })
                .collect(),
        )]),
        record("diagnostics", vec![strings(&manifest.diagnostics)]),
        caveats([
            "aggregate proof manifests are evidence only",
            "subsystem gates still control authority and side effects",
        ]),
    ])
}

#[test]
fn aggregate_proof_manifest_bytes_match_the_rail_encoding() {
    let subject = local_ref("subject");
    let obligations = vec![
        proof_obligation(ProofObligationSpec {
            id: "validation",
            class: "input-validation",
            subject_ref: &subject,
            decision: "pass",
        }),
        proof_obligation(ProofObligationSpec {
            id: "negative",
            class: "fail-closed-negative",
            subject_ref: &subject,
            decision: "deny",
        }),
    ];
    for required in [vec!["validation".to_string(), "negative".to_string()], vec![
        "replay".to_string(),
    ]] {
        let manifest = build_aggregate_manifest(&AggregateInput {
            manifest_id: "proof:parity".to_string(),
            subject_ref: subject.clone(),
            required_obligation_ids: required.clone(),
            obligations: obligations.clone(),
        })
        .expect("aggregate proof");
        let rail = rail_aggregate(&manifest, &required);
        assert_same_bytes(&manifest.value, &rail);
        assert_eq!(manifest.manifest_ref, molten_preserves_shell::canonical_hash(&rail).expect("rail ref"));
    }
}

fn rail_layered(manifest: &LayeredManifest) -> IoValue {
    record("layered-proof-manifest-v1", vec![
        string("molten.evidence.layered-proof-manifest.v1"),
        record("decision", vec![string(&manifest.decision)]),
        record("subject", vec![string(&manifest.subject_ref)]),
        record("layers", vec![sequence(
            manifest
                .layers
                .iter()
                .map(|layer| {
                    record("layer", vec![
                        record("id", vec![string(&layer.id)]),
                        record("role", vec![string(&layer.role)]),
                        record("subject", vec![string(&layer.subject_ref)]),
                        record("decision", vec![string(&layer.decision)]),
                        record("children", vec![strings(&layer.child_ids)]),
                        record("evidence", vec![strings(&layer.evidence_refs)]),
                        record("caveats", vec![strings(&layer.caveats)]),
                    ])
                })
                .collect(),
        )]),
        record("diagnostics", vec![strings(&manifest.diagnostics)]),
        caveats([
            "layered proof evidence does not promote trust automatically",
            "operator readbacks are non-normative summaries",
        ]),
    ])
}

#[test]
fn layered_proof_manifest_bytes_match_the_rail_encoding() {
    let subject = local_ref("layered-subject");
    let mut readback = proof_layer(ProofLayerSpec {
        id: "readback",
        role: "operator-readback",
        subject_ref: &subject,
        child_ids: vec!["release".to_string()],
    });
    readback.decision = "pass".to_string();
    let passing = vec![
        proof_layer(ProofLayerSpec {
            id: "release",
            role: "release",
            subject_ref: &subject,
            child_ids: vec!["gate".to_string()],
        }),
        proof_layer(ProofLayerSpec {
            id: "gate",
            role: "gate",
            subject_ref: &subject,
            child_ids: vec!["core".to_string()],
        }),
        proof_layer(ProofLayerSpec {
            id: "core",
            role: "pure-core",
            subject_ref: &subject,
            child_ids: Vec::new(),
        }),
    ];
    for layers in [passing, vec![readback]] {
        let manifest = build_layered_manifest(&LayeredInput {
            subject_ref: subject.clone(),
            layers,
        })
        .expect("layered proof");
        let rail = rail_layered(&manifest);
        assert_same_bytes(&manifest.value, &rail);
        assert_eq!(manifest.manifest_ref, molten_preserves_shell::canonical_hash(&rail).expect("rail ref"));
    }
}

fn rail_deny_path(matrix: &DenyPathMatrix, cases: &[DenyPathCaseInput]) -> IoValue {
    record("proof-deny-path-matrix-v1", vec![
        string("molten.evidence.proof-deny-path-matrix.v1"),
        record("decision", vec![string(&matrix.decision)]),
        record("gate", vec![string(&matrix.gate)]),
        record("subject", vec![string(&matrix.subject_ref)]),
        record("cases", vec![sequence(
            cases
                .iter()
                .map(|case| {
                    record("case", vec![
                        record("class", vec![string(&case.class)]),
                        record("fixture", vec![string(&case.fixture_ref)]),
                        record("expected-decision", vec![string(&case.expected_decision)]),
                        record("before-state", vec![optional(case.before_state_ref.as_deref())]),
                        record("after-state", vec![optional(case.after_state_ref.as_deref())]),
                        record("no-mutation", vec![optional(case.no_mutation_ref.as_deref())]),
                    ])
                })
                .collect(),
        )]),
        record("diagnostics", vec![strings(&matrix.diagnostics)]),
        caveats([
            "deny-path evidence proves only the declared gate scope",
            "logs are diagnostic-only",
        ]),
    ])
}

#[test]
fn deny_path_matrix_bytes_match_the_rail_encoding() {
    let complete = required_deny_classes().iter().map(|class| deny_case(class)).collect::<Vec<_>>();
    let mut partial = complete.clone();
    partial.retain(|case| case.class != "diagnostic-only-not-pass");
    partial[0].no_mutation_ref = None;
    for cases in [complete, partial] {
        let matrix = build_deny_path_matrix(&DenyPathMatrixInput {
            gate: "traceability".to_string(),
            subject_ref: local_ref("deny-subject"),
            cases: cases.clone(),
        })
        .expect("deny matrix");
        let rail = rail_deny_path(&matrix, &cases);
        assert_same_bytes(&matrix.value, &rail);
        assert_eq!(matrix.matrix_ref, molten_preserves_shell::canonical_hash(&rail).expect("rail ref"));
    }
}
