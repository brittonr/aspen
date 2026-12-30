use super::*;

#[test]
pub(super) fn baseline_check_denies_new_warning() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("baseline-new-warning");
    write_artifacts(&dir, noncritical_status_json(1), noncritical_summary_one(), object_corpus_json());
    let baseline = build_octet_warning_baseline(&baseline_input(&dir, "9999-01-01T00:00:00Z")).expect("write baseline");
    write_artifacts(&dir, noncritical_status_json(2), noncritical_summary_two(), object_corpus_json());
    let evaluation =
        check_octet_warning_baseline(&baseline_check_input(&dir, &baseline.baseline_value, "2026-05-31T00:00:00Z"))
            .expect("check baseline");

    assert_eq!(evaluation.decision, "deny");
    assert!(evaluation.diagnostics.iter().any(|diagnostic| diagnostic.contains("new or increased")));
}

#[test]
pub(super) fn baseline_check_allows_removed_warning() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("baseline-removed-warning");
    write_artifacts(&dir, noncritical_status_json(2), noncritical_summary_two(), object_corpus_json());
    let baseline = build_octet_warning_baseline(&baseline_input(&dir, "9999-01-01T00:00:00Z")).expect("write baseline");
    write_artifacts(&dir, noncritical_status_json(1), noncritical_summary_one(), object_corpus_json());
    let evaluation =
        check_octet_warning_baseline(&baseline_check_input(&dir, &baseline.baseline_value, "2026-05-31T00:00:00Z"))
            .expect("check baseline");

    assert_eq!(evaluation.decision, "pass");
    let receipt_text = to_text(&evaluation.receipt_value).expect("receipt text");
    assert!(receipt_text.contains("removed-findings"));
    assert!(receipt_text.contains("bool_naming"));
}

#[test]
pub(super) fn baseline_check_denies_expired_baseline() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("baseline-expired");
    write_artifacts(&dir, noncritical_status_json(1), noncritical_summary_one(), object_corpus_json());
    let baseline = build_octet_warning_baseline(&baseline_input(&dir, "2026-01-01T00:00:00Z")).expect("write baseline");
    let evaluation =
        check_octet_warning_baseline(&baseline_check_input(&dir, &baseline.baseline_value, "2026-05-31T00:00:00Z"))
            .expect("check baseline");

    assert_eq!(evaluation.decision, "deny");
    assert!(evaluation.diagnostics.iter().any(|diagnostic| diagnostic.contains("expired")));
}

#[test]
pub(super) fn baseline_check_denies_unreviewed_critical_warning() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("baseline-critical");
    write_artifacts(&dir, critical_status_json(), critical_summary(), object_corpus_json());
    let baseline = build_octet_warning_baseline(&baseline_input(&dir, "9999-01-01T00:00:00Z")).expect("write baseline");
    let evaluation =
        check_octet_warning_baseline(&baseline_check_input(&dir, &baseline.baseline_value, "2026-05-31T00:00:00Z"))
            .expect("check baseline");

    assert_eq!(evaluation.decision, "deny");
    assert!(evaluation.diagnostics.iter().any(|diagnostic| diagnostic.contains("unreviewed critical")));
}

#[test]
pub(super) fn baseline_check_accepts_exact_review_manifest_for_critical_warning() {
    let _workspace = pin_built_workspace();
    let dir = temp_dir("baseline-critical-reviewed");
    write_artifacts(&dir, critical_status_json(), critical_summary(), object_corpus_json());
    let baseline = build_octet_warning_baseline(&baseline_input(&dir, "9999-01-01T00:00:00Z")).expect("write baseline");
    let parsed = parse_warning_baseline(&baseline.baseline_value).expect("parse baseline");
    let finding_key = parsed.findings.keys().next().expect("finding key").clone();
    let review = build_octet_review_manifest(&OctetReviewManifestInput {
        profile: QUARANTINE_PROFILE.to_string(),
        expires_at: "9999-01-01T00:00:00Z".to_string(),
        finding_keys: vec![finding_key],
        rationale: "temporary test review".to_string(),
    })
    .expect("build review");
    let evaluation = check_octet_warning_baseline(&baseline_check_input_with_reviews(
        &dir,
        &baseline.baseline_value,
        "2026-05-31T00:00:00Z",
        vec![review.review_value],
    ))
    .expect("check baseline");

    assert_eq!(evaluation.decision, "pass");
    let receipt_text = to_text(&evaluation.receipt_value).expect("receipt text");
    assert!(receipt_text.contains("review-refs"));
}
