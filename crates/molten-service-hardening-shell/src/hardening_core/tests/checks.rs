use super::*;

#[test]
fn ci_test_run_receipt_binds_metadata_and_counts() {
    let receipt = build_ci_test_run_receipt(&CiTestRunInput {
        source_ref: local_ref("source"),
        profile_id: "ci".to_string(),
        command_surface: "cargo nextest run --profile ci".to_string(),
        nextest_config_ref: local_ref("nextest"),
        cargo_metadata_ref: local_ref("cargo"),
        binaries_metadata_ref: local_ref("binaries"),
        junit_ref: local_ref("junit"),
        counts: CiTestCounts {
            total: PASS_COUNT,
            passed: PASS_COUNT,
            failed: SKIP_COUNT,
            skipped: SKIP_COUNT,
        },
        decision: DECISION_PASS.to_string(),
        diagnostics: Vec::new(),
        caveats: vec![EVIDENCE_ONLY_CAVEAT.to_string()],
    })
    .expect("ci receipt");
    assert_eq!(receipt.decision, DECISION_PASS);
    assert!(receipt.diagnostics.is_empty());
}

#[test]
fn ci_test_run_receipt_denies_mismatched_counts_and_exploratory_pass() {
    let receipt = build_ci_test_run_receipt(&CiTestRunInput {
        source_ref: local_ref("source"),
        profile_id: "exploratory".to_string(),
        command_surface: "cargo nextest run --profile exploratory".to_string(),
        nextest_config_ref: local_ref("nextest"),
        cargo_metadata_ref: local_ref("cargo"),
        binaries_metadata_ref: local_ref("binaries"),
        junit_ref: local_ref("junit"),
        counts: CiTestCounts {
            total: PASS_COUNT,
            passed: PASS_COUNT,
            failed: FAIL_COUNT,
            skipped: SKIP_COUNT,
        },
        decision: DECISION_PASS.to_string(),
        diagnostics: Vec::new(),
        caveats: Vec::new(),
    })
    .expect("ci receipt");
    assert_eq!(receipt.decision, DECISION_DENY);
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic == "mismatched-counts"));
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic == "exploratory-pass-is-diagnostic-only"));
}

#[test]
fn tamper_matrix_requires_generated_negative_cases() {
    let family = TamperFamilyInput {
        family: "harness-report".to_string(),
        control_ref: local_ref("control"),
        parser: "parse_report".to_string(),
        gate: "gate-report".to_string(),
    };
    let matrix = build_tamper_matrix(&TamperMatrixInput {
        subject_ref: local_ref("subject"),
        families: vec![family],
        cases: all_tamper_cases("harness-report"),
    })
    .expect("tamper matrix");
    assert_eq!(matrix.decision, DECISION_PASS);
    assert_eq!(matrix.generated_cases.len(), required_tamper_mutations().len());
}

// r[verify molten.testing.evidence_matrix_native_producers]
#[test]
fn evidence_matrix_manifest_denies_one_command_aliased_across_rows() {
    let aliased = "cargo test --test collaborationnative one_ignored_rail -- --ignored";
    let mut entries = vec![
        matrix_entry(MatrixEntrySpec {
            id: REQUIREMENT_ID,
            kind: "positive",
        }),
        matrix_entry(MatrixEntrySpec {
            id: REQUIREMENT_ID,
            kind: "negative",
        }),
        matrix_entry(MatrixEntrySpec {
            id: SECOND_REQUIREMENT_ID,
            kind: "positive",
        }),
    ];
    for entry in &mut entries {
        entry.command = aliased.to_string();
        entry.target = format!("{}-{}", entry.requirement_id, entry.coverage_kind);
    }
    let manifest = build_matrix_manifest(&MatrixInput {
        requirements: vec![
            requirement(REQUIREMENT_ID, true),
            requirement(SECOND_REQUIREMENT_ID, false),
        ],
        entries,
        exemptions: Vec::new(),
    })
    .expect("evidence matrix");
    assert_eq!(manifest.decision, DECISION_DENY);
    assert!(manifest.diagnostics.iter().any(|diagnostic| diagnostic == &format!("aliased-command:{aliased}")));
    // Control: distinct commands for the same rows are not aliasing.
    let distinct = build_matrix_manifest(&MatrixInput {
        requirements: vec![requirement(REQUIREMENT_ID, true)],
        entries: vec![
            matrix_entry(MatrixEntrySpec {
                id: REQUIREMENT_ID,
                kind: "positive",
            }),
            matrix_entry(MatrixEntrySpec {
                id: REQUIREMENT_ID,
                kind: "negative",
            }),
        ],
        exemptions: Vec::new(),
    })
    .expect("evidence matrix");
    assert!(!distinct.diagnostics.iter().any(|diagnostic| diagnostic.starts_with("aliased-command:")));
}

#[test]
fn cli_receipt_first_gate_accepts_canonical_receipt_assertion() {
    let gate = build_cli_receipt_first_gate(&CliReceiptFirstInput {
        command: "molten test gate check".to_string(),
        evidence_bearing: true,
        canonical_artifact_refs: vec![local_ref("gate-receipt")],
        rendered_output_kinds: vec!["stdout".to_string()],
        negative_case: false,
        failure_artifact_ref: None,
        diagnostics: Vec::new(),
    })
    .expect("cli gate");
    assert_eq!(gate.decision, DECISION_PASS);
}

#[test]
fn cli_receipt_first_gate_denies_stdout_only_and_missing_negative_artifact() {
    let gate = build_cli_receipt_first_gate(&CliReceiptFirstInput {
        command: "molten test gate check".to_string(),
        evidence_bearing: true,
        canonical_artifact_refs: Vec::new(),
        rendered_output_kinds: vec!["stdout".to_string()],
        negative_case: true,
        failure_artifact_ref: None,
        diagnostics: Vec::new(),
    })
    .expect("cli gate");
    assert_eq!(gate.decision, DECISION_DENY);
    assert!(gate.diagnostics.iter().any(|diagnostic| diagnostic == "missing-canonical-artifact"));
    assert!(gate.diagnostics.iter().any(|diagnostic| diagnostic == "missing-negative-failure-artifact"));
}
