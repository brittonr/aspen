use super::*;

pub(super) const REQUIREMENT_ID: &str = "molten.testing.hardening.fixture";
pub(super) const SECOND_REQUIREMENT_ID: &str = "molten.testing.hardening.negative";
pub(super) const PASS_COUNT: u64 = 12;
pub(super) const FAIL_COUNT: u64 = 1;
pub(super) const SKIP_COUNT: u64 = 0;

pub(super) fn local_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

pub(super) fn requirement(id: &str, changed: bool) -> molten_evidence_cluster_shell::trace_core::RequirementInput {
    molten_evidence_cluster_shell::trace_core::RequirementInput {
        id: id.to_string(),
        source: "cairn/specs/testing-harness/spec.md".to_string(),
        kind: "evidence".to_string(),
        changed,
    }
}

pub(super) fn matrix_entry(spec: MatrixEntrySpec<'_>) -> MatrixEntryInput {
    let id = spec.id;
    let kind = spec.kind;
    MatrixEntryInput {
        requirement_id: id.to_string(),
        coverage_kind: kind.to_string(),
        evidence_scope: "cli".to_string(),
        target: format!("tests/{kind}.rs"),
        command: format!("cargo test {kind}"),
        artifact_refs: vec![local_ref(&format!("{id}-{kind}"))],
        receipt_ref: Some(local_ref(&format!("{id}-{kind}-receipt"))),
        caveats: vec!["evidence-only".to_string()],
    }
}

pub(super) fn all_tamper_cases(family: &str) -> Vec<TamperCaseInput> {
    required_tamper_mutations()
        .iter()
        .map(|mutation| TamperCaseInput {
            family: family.to_string(),
            mutation: (*mutation).to_string(),
            fixture_ref: local_ref(&format!("{family}-{mutation}")),
            expected_diagnostic: format!("deny-{mutation}"),
            decision: DECISION_DENY.to_string(),
            pass_evidence_ref: None,
        })
        .collect()
}

pub(super) fn replay_run(spec: ReplayRunSpec<'_>) -> ReplaySmokeRunInput {
    let label = spec.label;
    ReplaySmokeRunInput {
        role: spec.role.to_string(),
        report_ref: local_ref(&format!("{label}-report")),
        final_state_ref: local_ref(&format!("{label}-state")),
        effect_log_ref: local_ref(&format!("{label}-effects")),
        trace_ref: local_ref(&format!("{label}-trace")),
        diagnostics: Vec::new(),
    }
}

pub(super) fn semantic_profile(spec: SemanticProfileSpec<'_>) -> SemanticProfileInput {
    let mut profile = reviewed_nextest_profile_rows()
        .into_iter()
        .find(|profile| profile.profile_id == spec.id)
        .unwrap_or_else(|| {
            semantic_profile_row(ProfileRowInput {
                profile_id: spec.id,
                evidence_scope: spec.scope,
                filter_expression: "package(molten) & test(/fixture/)",
                retry_policy: "zero-retry",
                expected_junit_path: "target/nextest/fixture/junit.xml",
                cost_class: spec.cost,
                caveats: &["evidence-only"],
                excluded_partitions: &[],
                platform_required: false,
                platform_available: true,
            })
        });
    profile.evidence_scope = spec.scope.to_string();
    profile.cost_class = spec.cost.to_string();
    assert_eq!(profile.evidence_scope, spec.scope);
    assert_eq!(profile.cost_class, spec.cost);
    profile
}

// r[verify molten.testing.boundary_coverage.gate]
// r[verify molten.testing.boundary_coverage.positive_negative]
// r[verify molten.testing.boundary_coverage.exemptions]
// r[verify molten.testing.evidence_matrix.checked_in_manifest]
// r[verify molten.testing.evidence_matrix.changed_requirement_gate]
// r[verify molten.testing.evidence_matrix.receipt_backed_entries]
// r[verify molten.testing.evidence_matrix.exemptions]
// r[verify molten.testing.ci_run_receipt.canonical_receipt]
// r[verify molten.testing.ci_run_receipt.junit_view_only]
// r[verify molten.testing.ci_run_receipt.nix_nextest_binding]
// r[verify molten.testing.ci_run_receipt.deny_on_missing_metadata]
// r[verify molten.testing.tamper_matrix.generated_cases]
// r[verify molten.testing.tamper_matrix.coverage]
// r[verify molten.testing.tamper_matrix.fail_closed]
// r[verify molten.testing.hegel_counterexample.replay_fixture]
// r[verify molten.testing.hegel_counterexample.promotion]
// r[verify molten.testing.hegel_counterexample.redaction]
// r[verify molten.testing.replay_smoke.all_evidence_suites]
// r[verify molten.testing.replay_smoke.fresh_rerun]
// r[verify molten.testing.replay_smoke.non_replayable_excluded]
// r[verify molten.testing.nextest_profiles.semantic_partitions]
// r[verify molten.testing.nextest_profiles.config_readback]
// r[verify molten.testing.nextest_profiles.deterministic_exclusion]
// r[verify molten.testing.nextest_profiles.positive_negative_coverage]
// r[verify molten.testing.cli_receipt_first.normative_artifacts]
// r[verify molten.testing.cli_receipt_first.stdout_diagnostic_only]
// r[verify molten.testing.cli_receipt_first.negative_fail_closed]
#[test]
fn boundary_coverage_gate_passes_complete_positive_and_negative_boundaries() {
    let input = BoundaryCoverageGateInput {
        report_ref: local_ref("report"),
        suite_ref: local_ref("suite"),
        required: vec![
            BoundaryRequirementInput {
                class: "policy-pass".to_string(),
                polarity: "positive".to_string(),
                requirement_id: REQUIREMENT_ID.to_string(),
            },
            BoundaryRequirementInput {
                class: "policy-denial".to_string(),
                polarity: "negative".to_string(),
                requirement_id: REQUIREMENT_ID.to_string(),
            },
        ],
        observed: vec![
            BoundaryObservationInput {
                class: "policy-pass".to_string(),
                polarity: "positive".to_string(),
                requirement_id: REQUIREMENT_ID.to_string(),
                evidence_ref: local_ref("policy-pass"),
            },
            BoundaryObservationInput {
                class: "policy-denial".to_string(),
                polarity: "negative".to_string(),
                requirement_id: REQUIREMENT_ID.to_string(),
                evidence_ref: local_ref("policy-denial"),
            },
        ],
        exemptions: Vec::new(),
    };
    let gate = build_boundary_coverage_gate(&input).expect("boundary gate");
    assert_eq!(gate.decision, DECISION_PASS);
    assert!(gate.missing_classes.is_empty());
}

#[test]
fn boundary_coverage_gate_denies_missing_denial_and_bad_exemption() {
    let input = BoundaryCoverageGateInput {
        report_ref: local_ref("report"),
        suite_ref: local_ref("suite"),
        required: vec![BoundaryRequirementInput {
            class: "policy-denial".to_string(),
            polarity: "negative".to_string(),
            requirement_id: REQUIREMENT_ID.to_string(),
        }],
        observed: vec![BoundaryObservationInput {
            class: "unsupported".to_string(),
            polarity: "positive".to_string(),
            requirement_id: REQUIREMENT_ID.to_string(),
            evidence_ref: "not-a-ref".to_string(),
        }],
        exemptions: vec![BoundaryCoverageExemptionInput {
            class: "policy-denial".to_string(),
            reason: "vm-unavailable".to_string(),
            evidence_ref: "missing".to_string(),
            scope: "local".to_string(),
            caveat: "pass".to_string(),
        }],
    };
    let gate = build_boundary_coverage_gate(&input).expect("boundary gate");
    assert_eq!(gate.decision, DECISION_DENY);
    assert!(gate.diagnostics.iter().any(|diagnostic| diagnostic.contains("unsupported-boundary-class")));
    assert!(gate.diagnostics.iter().any(|diagnostic| diagnostic.contains("exemption-without-evidence")));
}

pub(super) fn check_evidence_matrix_accepts_positive_and_negative() {
    let entries = vec![
        matrix_entry(MatrixEntrySpec {
            id: REQUIREMENT_ID,
            kind: "positive",
        }),
        matrix_entry(MatrixEntrySpec {
            id: REQUIREMENT_ID,
            kind: "negative",
        }),
    ];
    let manifest = build_matrix_manifest(&MatrixInput {
        requirements: vec![requirement(REQUIREMENT_ID, true)],
        entries: entries.clone(),
        exemptions: Vec::new(),
    })
    .expect("evidence matrix");
    assert_eq!(manifest.decision, DECISION_PASS);
    assert!(manifest.missing_positive.is_empty());
    assert!(manifest.missing_negative.is_empty());
    assert_checked_in_row("evidence_matrix_manifest_accepts_positive_and_negative_entries", &entries, &manifest);
}

/// The checked-in `tests/evidence-matrix.ncl` row for this test binds the
/// manifest this test actually computes and the input artifact refs.
pub(super) fn assert_checked_in_row(test: &str, entries: &[MatrixEntryInput], manifest: &MatrixManifest) {
    let row = crate::evidence_matrix::entry(&format!("hardening_core::tests::{test} "));
    let mut artifact_refs: Vec<_> = entries.iter().flat_map(|entry| entry.artifact_refs.clone()).collect();
    artifact_refs.sort();
    assert_eq!(row.artifact_refs, artifact_refs, "matrix artifact refs for {test}");
    assert_eq!(row.receipt_ref, manifest.manifest_ref, "matrix receipt ref for {test}");
}

// r[verify molten.testing.evidence_matrix_native_producers]
#[test]
fn evidence_matrix_manifest_denies_placeholder_refs() {
    let mut positive = matrix_entry(MatrixEntrySpec {
        id: REQUIREMENT_ID,
        kind: "positive",
    });
    positive.receipt_ref = Some("blake3:0000000000000000000000000000000000000000000000000000000000000102".to_string());
    let mut negative = matrix_entry(MatrixEntrySpec {
        id: REQUIREMENT_ID,
        kind: "negative",
    });
    negative.artifact_refs =
        vec!["blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string()];
    let manifest = build_matrix_manifest(&MatrixInput {
        requirements: vec![requirement(REQUIREMENT_ID, true)],
        entries: vec![positive, negative],
        exemptions: vec![MatrixExemptionInput {
            requirement_id: REQUIREMENT_ID.to_string(),
            reason: "reviewed-placeholder-control".to_string(),
            evidence_ref: "blake3:0000000000000000000000000000000000000000000000000000000000000222".to_string(),
            scope: "integration".to_string(),
            review_note: "placeholder exemption evidence must deny".to_string(),
        }],
    })
    .expect("evidence matrix");
    assert_eq!(manifest.decision, DECISION_DENY);
    let placeholders =
        manifest.diagnostics.iter().filter(|diagnostic| diagnostic.starts_with("placeholder-ref:")).count();
    assert_eq!(placeholders, 3);
    assert!(!is_placeholder_ref(&local_ref("actual artifact bytes")));
}

pub(super) fn check_evidence_matrix_denies_missing_negative_and_stale() {
    let entries = vec![
        matrix_entry(MatrixEntrySpec {
            id: REQUIREMENT_ID,
            kind: "positive",
        }),
        matrix_entry(MatrixEntrySpec {
            id: SECOND_REQUIREMENT_ID,
            kind: "negative",
        }),
    ];
    let manifest = build_matrix_manifest(&MatrixInput {
        requirements: vec![requirement(REQUIREMENT_ID, true)],
        entries: entries.clone(),
        exemptions: Vec::new(),
    })
    .expect("evidence matrix");
    assert_eq!(manifest.decision, DECISION_DENY);
    assert_eq!(manifest.missing_negative, vec![REQUIREMENT_ID.to_string()]);
    assert!(manifest.diagnostics.iter().any(|diagnostic| diagnostic.contains("stale-requirement-id")));
    assert_checked_in_row("evidence_matrix_manifest_denies_missing_negative_and_stale_id", &entries, &manifest);
}
