use super::*;

struct CoverageRowSpec<'a> {
    subsystem: &'a str,
    workflow: &'a str,
    eligibility: CoverageEligibility,
}

fn coverage_row(spec: CoverageRowSpec<'_>) -> CoverageRow {
    CoverageRow {
        subsystem: spec.subsystem.to_string(),
        workflow: spec.workflow.to_string(),
        eligibility: spec.eligibility,
        fresh_run_ref: Some(DEFAULT_ARTIFACT_REF.to_string()),
        verify_ref: Some(DEFAULT_CLOSURE_REF.to_string()),
        second_fresh_run_ref: Some(DEFAULT_INITIAL_STATE_REF.to_string()),
        negative_evidence_ref: Some(DEFAULT_SCHEMA_REF.to_string()),
        index_ref: Some(DEFAULT_POLICY_REF.to_string()),
        caveat_refs: vec![DEFAULT_CAPABILITY_REF.to_string()],
    }
}

#[test]
fn coverage_matrix_passes_with_positive_and_negative_evidence() {
    let matrix = validate_coverage_matrix(&[
        coverage_row(CoverageRowSpec {
            subsystem: "harness",
            workflow: "report-replay",
            eligibility: CoverageEligibility::Deterministic,
        }),
        coverage_row(CoverageRowSpec {
            subsystem: "node-control",
            workflow: "workflow-bundle",
            eligibility: CoverageEligibility::Recorded,
        }),
    ])
    .expect("coverage matrix");
    assert_eq!(matrix.decision, "pass");
    let text = to_text(&matrix.value).expect("coverage text");
    assert!(text.contains("positive-and-negative-evidence"));
    assert!(text.contains("evidence-only"));
}

#[test]
fn coverage_matrix_denies_missing_duplicate_and_diagnostic_only_rows() {
    let mut missing = coverage_row(CoverageRowSpec {
        subsystem: "job-worker",
        workflow: "lease-replay",
        eligibility: CoverageEligibility::Deterministic,
    });
    missing.verify_ref = None;
    missing.negative_evidence_ref = None;
    let duplicate = coverage_row(CoverageRowSpec {
        subsystem: "job-worker",
        workflow: "lease-replay",
        eligibility: CoverageEligibility::Deterministic,
    });
    let matrix = validate_coverage_matrix(&[missing, duplicate]).expect("denied matrix");
    assert_eq!(matrix.decision, "deny");
    assert!(matrix.diagnostics.iter().any(|diagnostic| diagnostic.contains("missing replay verify")));
    assert!(matrix.diagnostics.iter().any(|diagnostic| diagnostic.contains("duplicate")));

    let diagnostic_only = coverage_row(CoverageRowSpec {
        subsystem: "live-wan",
        workflow: "soak",
        eligibility: CoverageEligibility::DiagnosticOnly,
    });
    let diagnostic_matrix = validate_coverage_matrix(&[diagnostic_only]).expect("diagnostic-only matrix");
    assert_eq!(diagnostic_matrix.decision, "deny");
    assert!(diagnostic_matrix.diagnostics.iter().any(|diagnostic| diagnostic.contains("diagnostic-only")));
}

#[test]
fn coverage_matrix_rejects_non_replayable_pass_claims_and_empty_matrix() {
    let non_replayable = coverage_row(CoverageRowSpec {
        subsystem: "external-service",
        workflow: "live-side-effect",
        eligibility: CoverageEligibility::NonReplayable,
    });
    let matrix = validate_coverage_matrix(&[non_replayable]).expect("non-replayable matrix");
    assert_eq!(matrix.decision, "deny");
    assert!(matrix.diagnostics.iter().any(|diagnostic| diagnostic.contains("non-replayable")));
    assert!(validate_coverage_matrix(&[]).is_err());
}

#[test]
fn trace_privacy_gates_sensitive_trace_and_snapshot_exports() {
    let input = TracePrivacyInput {
        trace_ref: DEFAULT_ARTIFACT_REF.to_string(),
        snapshot_ref: DEFAULT_INITIAL_STATE_REF.to_string(),
        requester_ref: DEFAULT_CAPABILITY_REF.to_string(),
        policy_ref: DEFAULT_POLICY_REF.to_string(),
        has_export_authority: false,
        contains_sensitive_refs: true,
    };
    let denied = trace_privacy_receipt(&input).expect("trace privacy deny");
    assert_eq!(denied.decision, "deny");
    assert_eq!(denied.receipt_ref, canonical_hash(&denied.value).expect("privacy receipt ref"));
    let denied_text = to_text(&denied.value).expect("render denied privacy receipt");
    assert!(denied_text.contains("policy-admission-before-render"));
    assert!(denied_text.contains("sensitive-trace-gated"));

    let redacted = trace_privacy_receipt(&TracePrivacyInput {
        has_export_authority: true,
        ..input.clone()
    })
    .expect("trace privacy redacted");
    assert_eq!(redacted.decision, "redacted");
    let redacted_text = to_text(&redacted.value).expect("render redacted privacy receipt");
    assert!(redacted_text.contains("redacted-view-when-authorized-sensitive"));

    let public = trace_privacy_receipt(&TracePrivacyInput {
        contains_sensitive_refs: false,
        ..input
    })
    .expect("trace privacy public");
    assert_eq!(public.decision, "pass");
}
