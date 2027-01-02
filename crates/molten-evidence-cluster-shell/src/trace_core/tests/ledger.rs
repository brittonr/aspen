use super::*;

#[test]
fn verification_run_receipts_derive_receipt_backed_coverage() {
    // r[verify molten.testing.receipt_driven_traceability.coverage_derivation]
    let positive = build_verification_run_receipt(&receipt_input(ReceiptInputSpec {
        requirement_id: REQUIREMENT_ID,
        coverage_kind: "positive",
        label: "positive",
        exit_status: 0,
    }))
    .expect("positive receipt");
    let negative = build_verification_run_receipt(&receipt_input(ReceiptInputSpec {
        requirement_id: REQUIREMENT_ID,
        coverage_kind: "negative",
        label: "negative",
        exit_status: 1,
    }))
    .expect("negative receipt");
    let coverage = coverage_from_verification_receipts(&[
        ReceiptCoverageSource {
            value: positive.value,
            target_exists: true,
        },
        ReceiptCoverageSource {
            value: negative.value,
            target_exists: true,
        },
    ])
    .expect("receipt coverage");
    let manifest = build_traceability_manifest(&TraceabilityInput {
        requirements: vec![requirement(RequirementSpec {
            id: REQUIREMENT_ID,
            kind: "evidence",
            changed: true,
        })],
        coverage,
        require_receipt_backed: true,
    })
    .expect("receipt-backed manifest");
    assert_eq!(manifest.decision, "pass");
    assert!(manifest.summary.compatibility_only.is_empty());
}

#[test]
fn receipt_backed_policy_denies_raw_compatibility_tuples() {
    let manifest = build_traceability_manifest(&TraceabilityInput {
        requirements: vec![requirement(RequirementSpec {
            id: REQUIREMENT_ID,
            kind: "evidence",
            changed: true,
        })],
        coverage: vec![CoverageInput {
            requirement_id: REQUIREMENT_ID.to_string(),
            positive: vec![artifact("positive")],
            negative: vec![artifact("negative")],
            exemption: None,
        }],
        require_receipt_backed: true,
    })
    .expect("manifest");
    assert_eq!(manifest.decision, "deny");
    assert_eq!(manifest.summary.stale_reference, vec![REQUIREMENT_ID.to_string()]);
}

#[test]
fn verification_receipt_denies_wrong_exit_for_negative_coverage() {
    let receipt = build_verification_run_receipt(&receipt_input(ReceiptInputSpec {
        requirement_id: REQUIREMENT_ID,
        coverage_kind: "negative",
        label: "bad-negative",
        exit_status: 0,
    }))
    .expect("negative receipt");
    assert_eq!(receipt.decision, "deny");
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic == "negative-run-did-not-deny"));
}

// r[verify molten.testing.receipt_driven_traceability.stale_receipt_denial]
#[test]
fn invalid_negative_runs_never_qualify_as_negative_coverage() {
    let positive = build_verification_run_receipt(&receipt_input(ReceiptInputSpec {
        requirement_id: REQUIREMENT_ID,
        coverage_kind: "positive",
        label: "positive",
        exit_status: 0,
    }))
    .expect("positive receipt");
    let mut missing_artifact = receipt_input(ReceiptInputSpec {
        requirement_id: REQUIREMENT_ID,
        coverage_kind: "negative",
        label: "negative-missing-artifact",
        exit_status: 1,
    });
    missing_artifact.artifact_refs.clear();
    for (negative, reason) in [
        (
            receipt_input(ReceiptInputSpec {
                requirement_id: REQUIREMENT_ID,
                coverage_kind: "negative",
                label: "negative-did-not-deny",
                exit_status: 0,
            }),
            "negative-run-did-not-deny",
        ),
        (missing_artifact, "missing-produced-artifact-ref"),
    ] {
        let negative = build_verification_run_receipt(&negative).expect("invalid run keeps a receipt");
        assert_eq!(negative.decision, "deny");
        let coverage = coverage_from_verification_receipts(&[
            ReceiptCoverageSource {
                value: positive.value.clone(),
                target_exists: true,
            },
            ReceiptCoverageSource {
                value: negative.value,
                target_exists: true,
            },
        ])
        .expect("invalid receipts stay parseable for audit");
        let manifest = build_traceability_manifest(&TraceabilityInput {
            requirements: vec![requirement(RequirementSpec {
                id: REQUIREMENT_ID,
                kind: "evidence",
                changed: true,
            })],
            coverage,
            require_receipt_backed: true,
        })
        .expect("manifest");
        assert_eq!(manifest.decision, "deny", "{reason}");
        assert!(manifest.summary.covered.is_empty(), "{reason}");
        assert_eq!(manifest.summary.stale_reference, vec![REQUIREMENT_ID.to_string()], "{reason}");
        let diagnostics = &manifest.entries[0].diagnostics;
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic.starts_with("stale-negative-invalid-run:")
                && diagnostic.ends_with(reason)),
            "{reason}: {diagnostics:?}"
        );
    }
}

// r[verify molten.testing.receipt_driven_traceability.coverage_derivation]
#[test]
fn a_receipt_with_a_dropped_run_diagnostic_is_rejected() {
    let input = receipt_input(ReceiptInputSpec {
        requirement_id: REQUIREMENT_ID,
        coverage_kind: "negative",
        label: "negative-did-not-deny",
        exit_status: 0,
    });
    let tampered = verification_run_receipt_value(&input, "deny", &[]).expect("tampered receipt value");
    assert!(
        coverage_from_verification_receipts(&[ReceiptCoverageSource {
            value: tampered,
            target_exists: true,
        }])
        .is_err()
    );
    let mut missing_artifact = receipt_input(ReceiptInputSpec {
        requirement_id: REQUIREMENT_ID,
        coverage_kind: "negative",
        label: "negative-missing-artifact",
        exit_status: 1,
    });
    missing_artifact.artifact_refs.clear();
    let tampered = verification_run_receipt_value(&missing_artifact, "deny", &[]).expect("tampered receipt value");
    assert!(
        coverage_from_verification_receipts(&[ReceiptCoverageSource {
            value: tampered,
            target_exists: true,
        }])
        .is_err()
    );
}

#[test]
fn aggregate_proof_requires_all_children_and_subjects() {
    let subject = local_ref("subject");
    let manifest = build_aggregate_manifest(&AggregateInput {
        manifest_id: "proof:complete".to_string(),
        subject_ref: subject.clone(),
        required_obligation_ids: vec!["validation".to_string(), "negative".to_string()],
        obligations: vec![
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
        ],
    })
    .expect("aggregate proof");
    assert_eq!(manifest.decision, "pass");
    let stale = build_aggregate_manifest(&AggregateInput {
        manifest_id: "proof:stale".to_string(),
        subject_ref: subject,
        required_obligation_ids: vec!["validation".to_string(), "negative".to_string(), "replay".to_string()],
        obligations: manifest.obligations,
    })
    .expect("stale aggregate proof");
    assert_eq!(stale.decision, "deny");
    assert!(stale.diagnostics.iter().any(|diagnostic| diagnostic == "missing-child:replay"));
}

#[test]
fn layered_proof_denies_cycles_and_readback_pass_promotion() {
    let subject = local_ref("layered-subject");
    let pass = build_layered_manifest(&LayeredInput {
        subject_ref: subject.clone(),
        layers: vec![
            proof_layer(ProofLayerSpec {
                id: "core",
                role: "pure-core",
                subject_ref: &subject,
                child_ids: Vec::new(),
            }),
            proof_layer(ProofLayerSpec {
                id: "gate",
                role: "gate",
                subject_ref: &subject,
                child_ids: vec!["core".to_string()],
            }),
            proof_layer(ProofLayerSpec {
                id: "replay",
                role: "replay",
                subject_ref: &subject,
                child_ids: vec!["gate".to_string()],
            }),
            proof_layer(ProofLayerSpec {
                id: "release",
                role: "release",
                subject_ref: &subject,
                child_ids: vec!["replay".to_string()],
            }),
        ],
    })
    .expect("layered proof");
    assert_eq!(pass.decision, "pass");
    let mut readback = proof_layer(ProofLayerSpec {
        id: "readback",
        role: "operator-readback",
        subject_ref: &subject,
        child_ids: vec!["release".to_string()],
    });
    readback.decision = "pass".to_string();
    let deny = build_layered_manifest(&LayeredInput {
        subject_ref: subject,
        layers: vec![readback],
    })
    .expect("diagnostic layer proof");
    assert_eq!(deny.decision, "deny");
    assert!(deny.diagnostics.iter().any(|diagnostic| diagnostic.contains("diagnostic-readback-used-as-pass")));
}

#[test]
fn deny_path_matrix_requires_no_mutation_and_all_classes() {
    let mut cases = required_deny_classes().iter().map(|class| deny_case(class)).collect::<Vec<_>>();
    let matrix = build_deny_path_matrix(&DenyPathMatrixInput {
        gate: "traceability".to_string(),
        subject_ref: local_ref("deny-subject"),
        cases: cases.clone(),
    })
    .expect("deny matrix");
    assert_eq!(matrix.decision, "pass");
    cases.retain(|case| case.class != "diagnostic-only-not-pass");
    let missing = build_deny_path_matrix(&DenyPathMatrixInput {
        gate: "traceability".to_string(),
        subject_ref: local_ref("deny-subject"),
        cases,
    })
    .expect("missing class matrix");
    assert_eq!(missing.decision, "deny");
    assert!(
        missing
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "missing-deny-class:diagnostic-only-not-pass")
    );
}
