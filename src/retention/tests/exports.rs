//! Candidate explain, bundle export, export profiles and bundle verification.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::scaffold::*;
use super::support::*;
use crate::custody::*;

#[test]
fn candidate_explain_lists_known_gc_evidence() {
    let root = temp_dir("retention-candidate-explain");
    let fixture = store_passing_plan_fixture(&root, "explain-pass");
    let flow = passing_flow(&root, &fixture, "ledger-gc");
    let explain = explain_candidate(CandidateExplainInput {
        root: &root,
        object_ref: &fixture.object_ref,
        object_kind: Some("chunk"),
        retention_class: Some(CLASS_DURABLE_VALUE),
        action: Some(ACTION_DELETE),
        subsystem: Some("ledger-gc"),
    })
    .expect("explain retention candidate");
    assert_eq!(explain.pin_refs.len(), 0);
    assert_eq!(explain.admission_refs.len(), 5);
    assert_eq!(explain.remote_clearance_refs.len(), 1);
    assert_eq!(explain.gc_plan_refs, vec![flow.plan.plan_ref.clone()]);
    assert_eq!(explain.gc_apply_refs, vec![flow.apply.apply_ref.clone()]);
    assert_eq!(explain.gc_execution_refs, vec![flow.execution.execution_ref.clone()]);
    assert_eq!(explain.gc_audit_refs, vec![flow.audit.audit_ref.clone()]);
    assert_eq!(explain.retention_receipt_refs.len(), 1);
    assert_eq!(explain.tombstone_refs.len(), 1);
    assert!(explain.diagnostics.is_empty());
    assert_summary_contains(&explain.value, "retention candidate explain");
    let bundle_dir = root.join("bundle");
    let bundle = export_candidate_bundle(CandidateBundleExportInput {
        root: &root,
        explain_value: &explain.value,
        out: &bundle_dir,
        profile: CandidateBundleExportProfile::Internal,
    })
    .expect("export retention candidate bundle");
    assert_eq!(bundle.explain_ref, explain.explain_ref);
    assert_eq!(bundle.artifact_refs.len(), 6);
    assert!(bundle.diagnostics.is_empty());
    assert!(bundle_dir.join("bundle.preserves").exists());
    assert!(bundle_dir.join("explain.preserves").exists());
    assert!(bundle_dir.join("artifacts/gc-plans").exists());
    assert_summary_contains(&bundle.value, "retention candidate bundle");
    let verify = verify_candidate_bundle(CandidateBundleVerifyInput {
        bundle_dir: &bundle_dir,
    })
    .expect("verify intact retention candidate bundle");
    assert_eq!(verify.decision, "pass");
    assert_eq!(verify.bundle_ref, bundle.bundle_ref);
    assert_eq!(verify.explain_ref, explain.explain_ref);
    assert_eq!(verify.artifact_refs.len(), 6);
    assert_eq!(verify.file_refs.len(), 6);
    assert!(verify.diagnostics.is_empty());
    assert_summary_contains(&verify.value, "retention candidate bundle verify");
    assert_tampered_bundle_denied(&bundle_dir, &flow.plan.plan_ref);
}

/// A tampered materialization receipt and a tampered bundled plan are each denied on verify.
fn assert_tampered_bundle_denied(bundle_dir: &std::path::Path, plan_ref: &str) {
    let materialization_receipt_path = bundle_dir.join(MATERIALIZATION_RECEIPT_FILE);
    let materialization_receipt_value =
        read_store_value(&materialization_receipt_path).expect("read candidate materialization receipt");
    let materialization_receipt = crate::materialization::parse_receipt(&materialization_receipt_value)
        .expect("parse candidate materialization receipt");
    assert!(materialization_receipt.valid());
    write_store_value(&materialization_receipt_path, &crate::codec::record("tampered", Vec::new()))
        .expect("tamper candidate materialization receipt");
    let invalid_receipt = verify_candidate_bundle(CandidateBundleVerifyInput { bundle_dir })
        .expect("verify invalid candidate materialization receipt");
    assert_eq!(invalid_receipt.decision, "deny");
    assert!(
        invalid_receipt
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.starts_with("retention-bundle-materialization-receipt-invalid:"))
    );
    write_store_value(&materialization_receipt_path, &materialization_receipt_value)
        .expect("restore candidate materialization receipt");
    let tampered_path = bundle_dir.join("artifacts/gc-plans").join(format!("{}.preserves", ref_file_name(plan_ref)));
    write_store_value(&tampered_path, &crate::codec::record("tampered", vec![crate::codec::string("plan")]))
        .expect("tamper bundle plan");
    let tampered = verify_candidate_bundle(CandidateBundleVerifyInput { bundle_dir })
        .expect("verify tampered retention candidate bundle");
    assert_eq!(tampered.decision, "deny");
    assert!(
        tampered
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.contains("retention-bundle-tampered-file:gc-plans"))
    );
}

#[test]
fn candidate_bundle_reports_missing_local_artifacts() {
    let root = temp_dir("retention-bundle-missing");
    let missing_ref = fake_ref("missing-plan");
    let object_ref = fake_ref("bundle-object");
    let explain_value = explain_fixture_value(&ExplainFixtureInput {
        object_ref: &object_ref,
        object_kind: Some("encrypted-ref"),
        retention_class: Some("private-secret-ref"),
        action: Some("delete"),
        subsystem: Some("ledger-gc"),
        gc_plan_refs: std::slice::from_ref(&missing_ref),
    });
    let bundle = export_candidate_bundle(CandidateBundleExportInput {
        root: &root,
        explain_value: &explain_value,
        out: &root.join("bundle"),
        profile: CandidateBundleExportProfile::Internal,
    })
    .expect("bundle with missing artifact diagnostic");
    assert!(bundle.artifact_refs.is_empty());
    assert_eq!(bundle.diagnostics, vec![format!("retention-bundle-missing-artifact:{missing_ref}")]);
    let verify = verify_candidate_bundle(CandidateBundleVerifyInput {
        bundle_dir: &root.join("bundle"),
    })
    .expect("verify missing artifact bundle");
    assert_eq!(verify.decision, "deny");
    assert!(
        verify
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.contains("retention-bundle-missing-file:gc-plans"))
    );
}

#[test]
fn candidate_bundle_profiles_deny_or_redact_sensitive_handoff() {
    let root = temp_dir("retention-bundle-profile");
    let object_ref = fake_ref("bundle-profile-object");
    let plan_ref = fake_ref("bundle-profile-plan");
    let explain_value = sensitive_explain_value(SensitiveExplainRefs {
        object_ref: &object_ref,
        plan_ref: &plan_ref,
    });
    let public_dir = root.join("public");
    let public_bundle = export_candidate_bundle(CandidateBundleExportInput {
        root: &root,
        explain_value: &explain_value,
        out: &public_dir,
        profile: CandidateBundleExportProfile::Public,
    })
    .expect("public profile bundle export");
    let public_profile = parse_candidate_bundle_profile(
        &read_store_value(&public_dir.join(PROFILE_FILE)).expect("read public bundle profile"),
    )
    .expect("parse public profile");
    assert_eq!(public_profile.bundle_ref, public_bundle.bundle_ref);
    assert_eq!(public_profile.profile, "public");
    assert_eq!(public_profile.decision, "deny");
    assert!(!public_profile.marker_refs.is_empty());
    assert!(
        public_profile
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.contains("retention-bundle-public-sensitive-markers"))
    );

    let diagnostic_dir = root.join("diagnostic");
    let diagnostic_bundle = export_candidate_bundle(CandidateBundleExportInput {
        root: &root,
        explain_value: &explain_value,
        out: &diagnostic_dir,
        profile: CandidateBundleExportProfile::Diagnostic,
    })
    .expect("diagnostic profile bundle export");
    let diagnostic_profile = parse_candidate_bundle_profile(
        &read_store_value(&diagnostic_dir.join(PROFILE_FILE)).expect("read diagnostic bundle profile"),
    )
    .expect("parse diagnostic profile");
    assert_eq!(diagnostic_profile.bundle_ref, diagnostic_bundle.bundle_ref);
    assert_eq!(diagnostic_profile.profile, "diagnostic");
    assert_eq!(diagnostic_profile.decision, "pass");
    assert!(!diagnostic_profile.marker_refs.is_empty());
    let redacted_explain = std::fs::read_to_string(diagnostic_dir.join(REDACTED_DIR).join("explain.preserves"))
        .expect("read redacted explain");
    assert!(!redacted_explain.contains(CLASS_PRIVATE_SECRET_REF));
    assert!(!redacted_explain.contains("encrypted-ref"));
    let verify = verify_candidate_bundle(CandidateBundleVerifyInput {
        bundle_dir: &diagnostic_dir,
    })
    .expect("verify diagnostic source bundle");
    assert_eq!(verify.decision, "deny");
}

struct SensitiveExplainRefs<'a> {
    object_ref: &'a str,
    plan_ref: &'a str,
}

fn sensitive_explain_value(refs: SensitiveExplainRefs<'_>) -> preserves::IOValue {
    let plan_refs = vec![refs.plan_ref.to_string()];
    explain_fixture_value(&ExplainFixtureInput {
        object_ref: refs.object_ref,
        object_kind: Some("encrypted-ref"),
        retention_class: Some(CLASS_PRIVATE_SECRET_REF),
        action: Some(ACTION_DELETE),
        subsystem: Some("ledger-gc"),
        gc_plan_refs: &plan_refs,
    })
}
