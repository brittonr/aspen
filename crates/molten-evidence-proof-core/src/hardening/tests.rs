// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn local_ref(label: &str) -> String {
    molten_preserves_core::identity::ContentRef::of_bytes(label.as_bytes()).into_string()
}

fn ci_input(decision: &str, counts: CiTestCounts) -> CiTestRunInput {
    CiTestRunInput {
        source_ref: local_ref("source"),
        profile_id: "ci".to_owned(),
        command_surface: "cargo nextest run --profile ci".to_owned(),
        nextest_config_ref: local_ref("config"),
        cargo_metadata_ref: local_ref("metadata"),
        binaries_metadata_ref: local_ref("binaries"),
        junit_ref: local_ref("junit"),
        counts,
        decision: decision.to_owned(),
        diagnostics: Vec::new(),
        caveats: Vec::new(),
    }
}

struct SmokeRunSpec<'a> {
    role: &'a str,
    report: &'a str,
}

fn run(spec: SmokeRunSpec<'_>) -> ReplaySmokeRunInput {
    ReplaySmokeRunInput {
        role: spec.role.to_owned(),
        report_ref: local_ref(spec.report),
        final_state_ref: local_ref("final"),
        effect_log_ref: local_ref("effects"),
        trace_ref: local_ref("trace"),
        diagnostics: Vec::new(),
    }
}

#[test]
fn reviewed_profile_rows_pass_the_profile_matrix() {
    let matrix = build_nextest_profile_matrix(&NextestProfileMatrixInput {
        profiles: reviewed_nextest_profile_rows(),
    })
    .expect("matrix");
    assert_eq!(matrix.decision, DECISION_PASS, "{:?}", matrix.diagnostics);
    assert_eq!(matrix.matrix_ref, molten_preserves_core::build::canonical_hash(&matrix.value));

    let mut unpartitioned = reviewed_nextest_profile_rows();
    unpartitioned[0].filter_expression = NEXTEST_ALL_FILTER.to_owned();
    unpartitioned.retain(|profile| profile.profile_id != "vm-platform");
    let denied = build_nextest_profile_matrix(&NextestProfileMatrixInput {
        profiles: unpartitioned,
    })
    .expect("matrix");
    assert!(denied.diagnostics.contains(&"unpartitioned-filter:fast-core".to_owned()));
    assert!(denied.diagnostics.contains(&"missing-profile:vm-platform".to_owned()));
}

#[test]
fn ci_receipts_deny_inconsistent_counts() {
    let counts = |total, passed, failed| CiTestCounts {
        total,
        passed,
        failed,
        skipped: 0,
    };
    assert_eq!(build_ci_test_run_receipt(&ci_input("pass", counts(3, 3, 0))).expect("receipt").decision, "pass");
    let failed = build_ci_test_run_receipt(&ci_input("pass", counts(3, 2, 2))).expect("receipt");
    assert_eq!(failed.decision, "deny");
    assert_eq!(failed.diagnostics, ["failed-tests-with-pass-decision", "mismatched-counts"]);
    assert_eq!(
        build_ci_test_run_receipt(&CiTestRunInput {
            profile_id: "nightly".to_owned(),
            ..ci_input("pass", counts(1, 1, 0))
        }),
        Err(crate::denial::KernelError::invalid("unsupported semantic profile nightly"))
    );
}

#[test]
fn tamper_matrix_requires_every_mutation_to_deny() {
    let family = TamperFamilyInput {
        family: "receipt".to_owned(),
        control_ref: local_ref("control"),
        parser: "parse".to_owned(),
        gate: "gate".to_owned(),
    };
    let case = |mutation: &str, decision: &str| TamperCaseInput {
        family: "receipt".to_owned(),
        mutation: mutation.to_owned(),
        fixture_ref: local_ref(mutation),
        expected_diagnostic: "denied".to_owned(),
        decision: decision.to_owned(),
        pass_evidence_ref: None,
    };
    let complete = REQUIRED_TAMPER_MUTATIONS.iter().map(|mutation| case(mutation, "deny")).collect::<Vec<_>>();
    let pass = build_tamper_matrix(&TamperMatrixInput {
        subject_ref: local_ref("subject"),
        families: vec![family.clone()],
        cases: complete,
    })
    .expect("matrix");
    assert_eq!(pass.decision, "pass");
    let partial = build_tamper_matrix(&TamperMatrixInput {
        subject_ref: local_ref("subject"),
        families: vec![family],
        cases: vec![case("stale-content-ref", "pass")],
    })
    .expect("matrix");
    assert!(partial.diagnostics.contains(&"tamper-case-not-deny:receipt:stale-content-ref".to_owned()));
    assert!(partial.diagnostics.contains(&"missing-tamper-case:receipt|missing-required-field".to_owned()));
}

#[test]
fn replay_smoke_detects_divergent_reruns() {
    let input = |runs| ReplaySmokeInput {
        suite_id: "suite".to_owned(),
        eligibility: "deterministic".to_owned(),
        runs,
        variance: Vec::new(),
        diagnostic_caveats: Vec::new(),
    };
    let same = build_replay_smoke_gate(&input(vec![
        run(SmokeRunSpec {
            role: "fresh",
            report: "r",
        }),
        run(SmokeRunSpec {
            role: "replay",
            report: "r",
        }),
        run(SmokeRunSpec {
            role: "fresh-rerun",
            report: "r",
        }),
    ]));
    assert_eq!(same.expect("gate").decision, "pass");
    let diverged = build_replay_smoke_gate(&input(vec![
        run(SmokeRunSpec {
            role: "fresh",
            report: "r",
        }),
        run(SmokeRunSpec {
            role: "replay",
            report: "other",
        }),
    ]))
    .expect("gate");
    assert_eq!(diverged.diagnostics, ["missing-replay-role:fresh-rerun", "report-ref-mismatch:replay"]);
}

#[test]
fn placeholder_refs_and_stale_boundary_artifacts_are_named() {
    assert!(is_placeholder_ref(&format!("blake3:{}", "a".repeat(64))));
    assert!(!is_placeholder_ref(&local_ref("real")));
    let gate = build_boundary_coverage_gate(&BoundaryCoverageGateInput {
        report_ref: local_ref("report"),
        suite_ref: local_ref("suite"),
        required: vec![BoundaryRequirementInput {
            class: "policy-denial".to_owned(),
            polarity: "negative".to_owned(),
            requirement_id: "molten.req".to_owned(),
        }],
        observed: vec![BoundaryObservationInput {
            class: "policy-pass".to_owned(),
            polarity: "positive".to_owned(),
            requirement_id: "molten.req".to_owned(),
            evidence_ref: "sha256:x".to_owned(),
        }],
        exemptions: Vec::new(),
    })
    .expect("gate");
    assert_eq!(gate.decision, "deny");
    assert_eq!(gate.diagnostics, [
        "missing-boundary:negative:policy-denial:molten.req",
        "stale-evidence-ref:policy-pass:invalid harness artifact: invalid boundary evidence ref sha256:x: invalid harness artifact: content ref must start with blake3:, got sha256:x",
    ]);
}
