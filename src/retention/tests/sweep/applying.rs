//! Applying a plan recomputes it, and execution and lifecycle checks keep the chain linked.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::super::scaffold::*;
use super::super::support::*;
use crate::retention::*;

#[test]
fn gc_apply_from_plan_writes_apply_receipt_and_tombstone() {
    let root = temp_dir("retention-gc-apply-pass");
    let fixture = store_passing_plan_fixture(&root, "apply-pass");
    let plan = store_gc_plan(GcPlanInput {
        root: &root,
        subsystem: "ledger-gc",
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        evidence: &fixture.evidence,
    })
    .expect("store apply plan");
    let apply = apply_gc_plan(GcApplyFromPlanInput {
        root: &root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply plan");
    assert_eq!(apply.decision, "pass");
    assert_eq!(apply.plan_ref, plan.plan_ref);
    assert_eq!(apply.recomputed_plan_ref, plan.plan_ref);
    assert!(apply.retention_receipt_ref.is_some());
    assert!(apply.tombstone_ref.is_some());
    assert_eq!(store_file_count(&gc_applies_dir(&root)), 1);
    assert_eq!(store_file_count(&tombstones_dir(&root)), 1);
    let parsed = parse_gc_apply(&apply.value).expect("parse apply");
    assert_eq!(parsed.apply_ref, apply.apply_ref);
    let receipt = read_receipt(&root, parsed.retention_receipt_ref.as_deref().expect("receipt ref"))
        .expect("read retention receipt");
    assert!(receipt.tombstone_ref.is_none());
    let tombstone = read_tombstone(&root, parsed.tombstone_ref.as_deref().expect("tombstone ref"))
        .expect("read retention tombstone");
    assert_eq!(tombstone.receipt_ref, receipt.receipt_ref);
}

#[test]
fn gc_apply_from_plan_denies_drift_before_tombstone() {
    let root = temp_dir("retention-gc-apply-drift");
    let fixture = store_passing_plan_fixture(&root, "apply-drift");
    let plan = store_gc_plan(GcPlanInput {
        root: &root,
        subsystem: "chunk-gc",
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        evidence: &fixture.evidence,
    })
    .expect("store drift plan");
    let pin = pin_object(&root, PinInput {
        object_ref: fixture.object_ref.clone(),
        object_kind: "chunk".to_string(),
        retention_class: CLASS_DURABLE_VALUE.to_string(),
        source: SOURCE_OPERATOR_HOLD.to_string(),
        reason: "operator hold after plan".to_string(),
        owner_ref: fixture.requester_ref.clone(),
        expiry_ref: None,
        policy_refs: fixture.evidence.policy_refs.clone(),
        evidence_refs: fixture.evidence.evidence_refs.clone(),
        has_authority: true,
    })
    .expect("pin after plan");
    assert_eq!(pin.receipt.decision, "pass");
    let receipt_count = store_file_count(&receipts_dir(&root));
    let apply = apply_gc_plan(GcApplyFromPlanInput {
        root: &root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply drift plan");
    assert_eq!(apply.decision, "deny");
    assert!(apply.retention_receipt_ref.is_none());
    assert!(apply.tombstone_ref.is_none());
    assert!(apply.diagnostics.iter().any(|diagnostic| diagnostic == "retention-gc-apply-plan-drift"));
    assert!(apply.diagnostics.iter().any(|diagnostic| diagnostic == "active-pins-present"));
    assert_eq!(store_file_count(&tombstones_dir(&root)), 0);
    assert_eq!(store_file_count(&receipts_dir(&root)), receipt_count);
}

#[test]
fn gc_apply_from_denied_plan_writes_only_apply_receipt() {
    let root = temp_dir("retention-gc-apply-denied-plan");
    let fixture = store_passing_plan_fixture(&root, "apply-denied-plan");
    let mut evidence = fixture.evidence;
    evidence.remote_clearance_refs = Vec::new();
    let plan = store_gc_plan(GcPlanInput {
        root: &root,
        subsystem: "ledger-gc",
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        evidence: &evidence,
    })
    .expect("store denied plan");
    assert_eq!(plan.decision, "deny");
    let apply = apply_gc_plan(GcApplyFromPlanInput {
        root: &root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply denied plan");
    assert_eq!(apply.decision, "deny");
    assert!(apply.retention_receipt_ref.is_none());
    assert!(apply.tombstone_ref.is_none());
    assert!(apply.diagnostics.iter().any(|diagnostic| diagnostic == "retention-gc-apply-plan-not-pass"));
    assert_eq!(store_file_count(&tombstones_dir(&root)), 0);
}

#[test]
fn gc_execution_scope_mismatch_denies_before_subsystem_mutation() {
    let root = temp_dir("retention-gc-execution-scope-mismatch");
    let fixture = store_passing_plan_fixture(&root, "execution-scope-mismatch");
    let plan = store_gc_plan(GcPlanInput {
        root: &root,
        subsystem: "ledger-gc",
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        evidence: &fixture.evidence,
    })
    .expect("store plan");
    let apply = apply_gc_plan(GcApplyFromPlanInput {
        root: &root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply plan");
    let wrong_object_ref = fake_ref("wrong-execution-object");
    let execution = store_gc_execution_gate(GcExecutionGateInput {
        root: &root,
        subsystem: "ledger-gc",
        action: ACTION_DELETE,
        object_ref: &wrong_object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        apply_ref: Some(&apply.apply_ref),
    })
    .expect("store mismatched execution gate");
    assert_eq!(execution.decision, "deny");
    assert!(
        execution
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "retention-gc-execute-apply-scope-mismatch")
    );
    let audit = audit_gc_execution(GcAuditInput {
        root: &root,
        execution_ref: &execution.execution_ref,
    })
    .expect("audit mismatched execution");
    assert_eq!(audit.decision, "deny");
    let lifecycle = evaluate_gc_lifecycle(RetentionGcLifecycleInput {
        plan: Some(&plan),
        apply: Some(&apply),
        execution: Some(&execution),
        audit: Some(&audit),
    });
    assert_eq!(lifecycle.decision, "deny");
    assert!(
        lifecycle
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "retention-gc-lifecycle-apply-execution-scope-mismatch")
    );
}

#[test]
fn gc_lifecycle_core_denies_broken_chain_links() {
    let root = temp_dir("retention-gc-lifecycle-broken");
    let fixture = store_passing_plan_fixture(&root, "lifecycle-broken");
    let flow = passing_flow(&root, &fixture, "ledger-gc");
    let mut wrong_execution = flow.execution.clone();
    wrong_execution.plan_ref = Some(fake_ref("wrong-plan-link"));
    let broken_execution = evaluate_gc_lifecycle(RetentionGcLifecycleInput {
        plan: Some(&flow.plan),
        apply: Some(&flow.apply),
        execution: Some(&wrong_execution),
        audit: Some(&flow.audit),
    });
    assert_eq!(broken_execution.decision, "deny");
    assert!(
        broken_execution
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "retention-gc-lifecycle-execution-plan-mismatch")
    );

    let mut wrong_audit = flow.audit.clone();
    wrong_audit.apply_ref = Some(fake_ref("wrong-apply-link"));
    let broken_audit = evaluate_gc_lifecycle(RetentionGcLifecycleInput {
        plan: Some(&flow.plan),
        apply: Some(&flow.apply),
        execution: Some(&flow.execution),
        audit: Some(&wrong_audit),
    });
    assert_eq!(broken_audit.decision, "deny");
    assert!(
        broken_audit
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "retention-gc-lifecycle-audit-apply-mismatch")
    );
}
