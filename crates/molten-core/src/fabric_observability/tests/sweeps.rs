use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn integrity_plan() -> IntegrityPlan {
    IntegrityPlan {
        schema: INTEGRITY_PLAN_SCHEMA.to_string(),
        plan_ref: test_ref("integrity-plan"),
        profile_ref: profile().profile_ref,
        scope_ref: test_ref("durable-namespace"),
        generation: GENERATION_ONE,
        read_only: true,
        require_complete: true,
        max_items: MAX_SCAN_ITEMS,
        max_findings: MAX_FINDINGS,
        targets: vec![IntegrityTarget {
            item_ref: test_ref("item-a"),
            kind: IntegrityTargetKind::Content,
            expected_content_ref: Some(test_ref("content-a")),
            expected_length: Some(EXPECTED_LENGTH),
        }],
        resource_ref: test_ref("scan-resource"),
        policy_refs: vec![test_ref("scan-policy")],
        evidence_refs: vec![test_ref("scan-evidence")],
        non_claims: REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
    }
}

fn scan(status: ScanItemStatus, content_ref: Option<String>) -> ScanObservation {
    ScanObservation {
        schema: SCAN_OBSERVATION_SCHEMA.to_string(),
        observation_ref: test_ref("scan-observation"),
        plan_ref: integrity_plan().plan_ref,
        item_ref: test_ref("item-a"),
        kind: IntegrityTargetKind::Content,
        status,
        observed_content_ref: content_ref,
        observed_length: Some(EXPECTED_LENGTH),
        evidence_refs: vec![test_ref("scan-item-evidence")],
    }
}

fn complete_scan() -> ScanCompletion {
    ScanCompletion {
        scanned_items: 1,
        declared_items: 1,
        exhausted: true,
        cancelled: false,
        unavailable: false,
    }
}

// r[verify molten.fabric_observability.integrity_readonly]
#[test]
fn integrity_pass_failure_and_partial_results_never_mutate() {
    let profile = profile();
    let plan = integrity_plan();
    let passed = evaluate_integrity_plan(
        &profile,
        &plan,
        &[scan(ScanItemStatus::Present, Some(test_ref("content-a")))],
        &complete_scan(),
    );
    assert_eq!(passed.decision, IntegrityDecision::Pass);
    assert!(passed.complete);
    assert!(!passed.mutation_performed);

    let corrupt = evaluate_integrity_plan(
        &profile,
        &plan,
        &[scan(ScanItemStatus::Corrupt, Some(test_ref("corrupt-content")))],
        &complete_scan(),
    );
    assert_eq!(corrupt.decision, IntegrityDecision::Fail);
    assert!(corrupt.findings.iter().any(|finding| finding.class == FindingClass::Corrupt));
    assert!(corrupt.findings.iter().all(|finding| !finding.grants_mutation_authority));
    assert!(!corrupt.mutation_performed);

    let partial_completion = ScanCompletion {
        scanned_items: 0,
        declared_items: 1,
        exhausted: false,
        cancelled: false,
        unavailable: false,
    };
    let partial = evaluate_integrity_plan(&profile, &plan, &[], &partial_completion);
    assert_eq!(partial.decision, IntegrityDecision::Partial);
    assert!(!partial.complete);

    let overclaimed = evaluate_integrity_plan(&profile, &plan, &[], &complete_scan());
    assert_ne!(overclaimed.decision, IntegrityDecision::Pass);
    assert!(!overclaimed.complete);

    let mut mutating_plan = plan;
    mutating_plan.read_only = false;
    let denied = evaluate_integrity_plan(&profile, &mutating_plan, &[], &partial_completion);
    assert_eq!(denied.decision, IntegrityDecision::Deny);
    assert!(denied.issues.contains(&ObservabilityIssue::MutationWithoutAuthority));
}

// r[verify molten.fabric_observability.integrity_readonly]
// r[verify molten.fabric_observability.health_scope]
#[test]
fn findings_and_telemetry_are_not_authority() {
    let finding_ref = test_ref("finding");
    assert_eq!(admit_integrity_mutation(&finding_ref, None), AuthorityDecision::Deny);
    assert_eq!(observation_authority_decision(), AuthorityDecision::Deny);
    let authority = IntegrityMutationAuthority {
        schema: INTEGRITY_MUTATION_AUTHORITY_SCHEMA.to_string(),
        operation: IntegrityMutationOperation::Quarantine,
        authority_ref: test_ref("quarantine-authority"),
        policy_ref: test_ref("quarantine-policy"),
        finding_refs: vec![finding_ref.clone()],
    };
    assert_eq!(admit_integrity_mutation(&finding_ref, Some(&authority)), AuthorityDecision::Admit);
    assert_eq!(admit_integrity_mutation(&test_ref("other-finding"), Some(&authority)), AuthorityDecision::Deny);
}

// r[verify molten.fabric_observability.integrity_readonly]
#[test]
fn finding_limit_is_reported_once_and_caps_findings_in_target_order() {
    let profile = profile();
    let mut plan = integrity_plan();
    plan.max_findings = 1;
    let mut second = plan.targets[0].clone();
    second.item_ref = test_ref("item-b");
    plan.targets.push(second);
    let completion = ScanCompletion {
        scanned_items: 0,
        declared_items: 2,
        exhausted: false,
        cancelled: false,
        unavailable: false,
    };
    let result = evaluate_integrity_plan(&profile, &plan, &[], &completion);
    assert_eq!(result.issues, vec![ObservabilityIssue::FindingLimitExceeded]);
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].finding_id, "finding-0-missing");
    assert_eq!(result.findings[0].item_ref, Some(test_ref("item-a")));
    assert_eq!(result.decision, IntegrityDecision::Unavailable);
    assert!(!result.complete);
}
