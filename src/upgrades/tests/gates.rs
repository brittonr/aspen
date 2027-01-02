//! Cleanup evidence, strict Octet source gates, external-workflow non-claims, and plan invariants.

use std::collections::*;

use super::*;

type TestCase = hegel::TestCase;
type UpgradeStore = crate::local_store::UpgradeStoreRoot;

struct TranscriptPlanSpec<'a> {
    session_id: &'a str,
    reason: &'a str,
    summary: &'a str,
}

fn transcript_plan_input(spec: TranscriptPlanSpec<'_>) -> UpgradePlanInput {
    UpgradePlanInput {
        session_id: spec.session_id.to_string(),
        reason: spec.reason.to_string(),
        summary: spec.summary.to_string(),
        initiator_ref: test_ref("initiator"),
        capability_refs: vec![test_ref("upgrade-capability")],
        affected_refs: vec![test_ref("affected")],
        impact_refs: vec![test_ref("affected")],
        tasks: vec![UpgradeTaskInput {
            task_id: "transcript".to_string(),
            kind: "transcript-rerun".to_string(),
            subject: "source-gate".to_string(),
            from_ref: None,
            to_ref: None,
            precondition_refs: vec![test_ref("transcript")],
            postcondition_refs: Vec::new(),
            reversible: true,
        }],
        compatibility: UpgradeCompatibilityWindow {
            old_refs: vec![test_ref("old")],
            new_refs: vec![test_ref("new")],
            expires_at: None,
            policy_refs: vec![test_ref("compat-policy")],
        },
        rollback_refs: vec![test_ref("old")],
        policy_refs: vec![test_ref("upgrade-policy")],
        evidence_refs: vec![test_ref("transcript-pass")],
        source_gate_receipt_values: source_gate_values(),
    }
}

#[test]
fn cleanup_task_requires_retention_and_dependency_impact_evidence() {
    let root = temp_dir("upgrade-cleanup-evidence");
    let store = UpgradeStore::open(&root.join("upgrades")).expect("upgrade store");
    let ledger_root = root.join("ledger");
    let artifact = crate::journal::import_artifact(&ledger_root, &parse_text("<old-artifact>").expect("artifact"))
        .expect("import artifact")
        .artifact_ref;
    let mut input = transcript_plan_input(TranscriptPlanSpec {
        session_id: "session-cleanup",
        reason: "cleanup",
        summary: "cleanup needs retention evidence",
    });
    input.affected_refs = vec![artifact.clone()];
    input.impact_refs = vec![artifact.clone()];
    input.tasks = vec![UpgradeTaskInput {
        task_id: "cleanup".to_string(),
        kind: "cleanup".to_string(),
        subject: "cleanup".to_string(),
        from_ref: Some(artifact.clone()),
        to_ref: None,
        precondition_refs: Vec::new(),
        postcondition_refs: Vec::new(),
        reversible: false,
    }];
    input.compatibility.old_refs = vec![artifact.clone()];
    input.compatibility.new_refs = vec![test_ref("replacement")];
    input.rollback_refs = vec![artifact];
    input.evidence_refs = vec![test_ref("review-evidence")];
    let created =
        create_session(&store, &upgrade_plan_value(&input).expect("cleanup plan")).expect("create cleanup plan");
    let cleanup = execute_task(&store, &ledger_root, PlanTaskKey {
        plan_ref: &created.plan.plan_ref,
        task_id: "cleanup",
    })
    .expect("cleanup denied");
    assert_eq!(cleanup.receipt.decision, "deny");
    assert!(text(&cleanup.receipt.value).contains("retention"));
}

#[test]
fn upgrade_plan_requires_valid_source_gate_receipt_content() {
    let base_input = || {
        transcript_plan_input(TranscriptPlanSpec {
            session_id: "session-source-gate",
            reason: "source gate",
            summary: "validate strict source gate",
        })
    };
    let pass = upgrade_plan_value(&base_input()).expect("passing source gate plan");
    let plan = parse_upgrade_plan(&pass).expect("parse pass plan");
    assert!(plan.evidence_refs.len() > 1);

    let mut missing = base_input();
    missing.source_gate_receipt_values.clear();
    let missing = upgrade_plan_value(&missing).expect_err("missing source gate denied");
    assert!(missing.to_string().contains("strict Octet source gate"), "{missing}");

    let denied_gate = parse_text(
        &text(&crate::quality::synthetic_clean_lint_receipt_for_tests().expect("source gate fixture")).replacen(
            "<decision \"pass\">",
            "<decision \"deny\">",
            1,
        ),
    )
    .expect("denied gate parse");
    let mut denied = base_input();
    denied.source_gate_receipt_values = vec![denied_gate];
    let denied = upgrade_plan_value(&denied).expect_err("denied source gate rejected");
    assert!(denied.to_string().contains("source gate validation failed"), "{denied}");
}

/// The plan's evidence holds the source-gate port's validation ref for the plan's own subject, so
/// the shell neither validates another subject nor reports the requirement ref in its place.
#[test]
fn plan_evidence_binds_the_source_gate_validation_for_its_subject() {
    let input = transcript_plan_input(TranscriptPlanSpec {
        session_id: "session-gate-binding",
        reason: "source gate",
        summary: "bind the gate validation",
    });
    let gate = source_gate_values().remove(0);
    let validate = |subject_ref: String| {
        crate::quality::verify_tree_lint_check(&crate::quality::SourceCheckValidationInput {
            consumer: "upgrade-plan".to_string(),
            subject_ref,
            receipt_value: Some(gate.clone()),
            source_scope: Vec::new(),
        })
        .expect("source gate validation")
    };
    let subject_ref = |session_id: &str| {
        molten_catalog_upgrades_core::migrations::source_gate_subject_ref(session_id, &input.affected_refs)
    };
    let expected = validate(subject_ref(&input.session_id));
    let other = validate(subject_ref("session-other-subject"));
    assert_eq!((expected.decision.as_str(), other.decision.as_str()), ("pass", "pass"));
    let plan = parse_upgrade_plan(&upgrade_plan_value(&input).expect("plan")).expect("parse plan");
    let holds = |reference: &str| plan.evidence_refs.iter().any(|evidence| evidence == reference);
    assert_eq!(
        (holds(&expected.validation_ref), holds(&other.validation_ref), holds(&expected.requirement_ref)),
        (true, false, false)
    );
}

/// A plan that claims to replace source control or human review is denied.
#[test]
fn source_control_replacement_claims_are_denied() {
    let input = transcript_plan_input(TranscriptPlanSpec {
        session_id: "session-bad-claim",
        reason: "compatible with UCM",
        summary: "replace git and human review",
    });
    let denied = upgrade_plan_value(&input).expect_err("UCM/source-control replacement claim denied");
    assert!(denied.to_string().contains("UCM compatibility"), "{denied}");
}

#[hegel::test(test_cases = 16)]
fn hegel_upgrade_plan_hash_task_order_and_impact_invariants(tc: TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(1_000_000));
    let root = temp_dir("upgrade-hegel");
    let ledger_root = root.join("ledger");
    let import = |value| crate::journal::import_artifact(&ledger_root, &value).expect("import").artifact_ref;
    let base = import(record("artifact", vec![string(format!("base-{salt}"))]));
    let dependent = import(record("dependent", vec![string(&base), string(format!("dep-{salt}"))]));
    let other = import(record("other", vec![string(format!("other-{salt}"))]));
    let impact_one = compute_impact_set(&ledger_root, std::slice::from_ref(&base)).expect("impact one");
    let impact_two = compute_impact_set(&ledger_root, &[base.clone(), other.clone()]).expect("impact two");
    assert!(impact_one.contains(&base));
    assert!(impact_one.contains(&dependent));
    assert!(impact_one.iter().all(|impacted| impact_two.contains(impacted)));
    let input = NameMovePlanInput {
        session_id: format!("session-{salt}"),
        name: format!("name-{salt}"),
        from_ref: base,
        to_ref: other,
        initiator_ref: test_ref(&format!("initiator-{salt}")),
        capability_refs: vec![test_ref(&format!("cap-{salt}"))],
        policy_refs: vec![test_ref(&format!("policy-{salt}"))],
        evidence_refs: vec![test_ref(&format!("evidence-{salt}"))],
        source_gate_receipt_values: source_gate_values(),
    };
    let first = name_move_plan_value(&ledger_root, &input).expect("first plan");
    let second = name_move_plan_value(&ledger_root, &input).expect("second plan");
    assert_eq!(canonical_hash(&first).expect("first hash"), canonical_hash(&second).expect("second hash"));
    let plan = parse_upgrade_plan(&first).expect("parse plan");
    assert!(
        plan.tasks.iter().position(|task| task.kind == "transcript-rerun")
            < plan.tasks.iter().position(|task| task.kind == "cutover")
    );
    let old: BTreeSet<_> = plan.compatibility.old_refs.iter().collect();
    assert!(plan.compatibility.new_refs.iter().all(|new_ref| !old.contains(new_ref)));
}
