//! Remote admission: the strict Octet source gate, the labelled unqualified fixture gate, and
//! denial of missing targets and non-artifact stages.

use super::*;

// r[verify molten.octet_source_gate_receipt_validation.spec.unqualified_fixture_denied]
// r[verify molten.operator_dogfood_node_workflow.spec.unqualified_fixture_gate]
#[test]
fn fixture_gate_is_denied_by_strict_admission_and_labelled_in_fixture_admission() {
    let case = copy_case();
    let sync_ref = assert_copy(&case);
    let context_ref = install_job_execute_authority_context(&case.target, &case.installed_job.job_ref);
    let fixture = crate::octet_gate::UnqualifiedFixtureGate::new("dogfood:local-node").expect("fixture gate");
    // Even registered under the Octet gate kind, the fixture is not an Octet gate receipt.
    crate::artifacts::install_artifact(&case.target, &crate::artifacts::ArtifactInstallInput {
        kind: "octet-gate-receipt".to_string(),
        payload: fixture.value().clone(),
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![test_ref("octet-policy")],
        evidence_refs: vec![test_ref("octet-evidence")],
        installer_ref: test_ref("octet-installer"),
        capability_refs: vec![test_ref("octet-capability")],
    })
    .expect("install fixture under gate kind");
    let request = job_admission_request_value(AdmissionRequestValueInput {
        job_ref: &case.installed_job.job_ref,
        sync_ref: &sync_ref,
        stage_ids: &[],
        target_peer: "peer:loopback",
        policy_refs: &[test_ref("admit-policy")],
        capability_refs: std::slice::from_ref(&context_ref),
        evidence_refs: &[sync_ref.clone(), fixture.gate_ref().to_string()],
        resource_refs: &[test_ref("resource-1"), test_ref("resource-2")],
    })
    .expect("admission request");

    let strict = admission_loopback(&case.target, &request).expect("strict admission");
    assert_eq!(strict.plan.decision, "deny");
    assert!(strict.plan.diagnostics.iter().any(|diagnostic| diagnostic.contains("strict Octet source gate")));

    let admitted =
        admission_loopback_with_unqualified_fixture_gate(&case.target, &request, &fixture).expect("fixture admission");
    assert_eq!(admitted.plan.decision, "pass");
    assert!(admitted.plan.is_unqualified_fixture_gate);
    assert_eq!(admitted.plan.source_gate_validation_refs, vec![fixture.validation_ref().to_string()]);
    for value in [&admitted.plan.value, &admitted.receipt_value] {
        let text = crate::preserves_rail::to_text(value).expect("admission text");
        assert!(text.contains(r#"<check "strict-octet-source-gate-bound" "fail">"#), "{text}");
        assert!(text.contains(r#"<check "unqualified-fixture-source-gate" "pass">"#), "{text}");
    }

    let unbound = job_admission_request_value(AdmissionRequestValueInput {
        job_ref: &case.installed_job.job_ref,
        sync_ref: &sync_ref,
        stage_ids: &[],
        target_peer: "peer:loopback",
        policy_refs: &[test_ref("admit-policy")],
        capability_refs: std::slice::from_ref(&context_ref),
        evidence_refs: std::slice::from_ref(&sync_ref),
        resource_refs: &[test_ref("resource-1"), test_ref("resource-2")],
    })
    .expect("unbound request");
    let denied =
        admission_loopback_with_unqualified_fixture_gate(&case.target, &unbound, &fixture).expect("unbound fixture");
    assert_eq!(denied.plan.decision, "deny");
}

#[test]
fn remote_admission_denies_missing_targets_and_non_artifact_stages() {
    let root = temp_dir("job-admit-deny");
    let registry = root.join("registry");
    let dag_value = pipeline_value().expect("dag");
    let installed = install_job_dag(&registry, &dag_value).expect("install dag");
    let sync_ref = test_ref("sync-receipt");
    let request = job_admission_request_value(AdmissionRequestValueInput {
        job_ref: &installed.job_ref,
        sync_ref: &sync_ref,
        stage_ids: &[],
        target_peer: "peer:loopback",
        policy_refs: &[test_ref("policy")],
        capability_refs: &[test_ref("capability")],
        evidence_refs: &[sync_ref.clone(), test_ref("octet-gate")],
        resource_refs: &[
            test_ref("resource-a"),
            test_ref("resource-b"),
            test_ref("resource-c"),
            test_ref("resource-d"),
        ],
    })
    .expect("request");
    let denied = admission_plan_value(&registry, &request).expect("admission denial");
    assert_eq!(denied.decision, "deny");
    assert!(denied.diagnostics.iter().any(|diagnostic| diagnostic.contains("artifact-backed executable")));

    let missing = admission_plan_value(&root.join("empty-target"), &request).expect("missing target denial");
    assert_eq!(missing.decision, "deny");
    assert!(missing.diagnostics.iter().any(|diagnostic| diagnostic.contains("target job not available")));
}
