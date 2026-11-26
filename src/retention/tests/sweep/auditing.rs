//! GC audits bind plan, apply, execution, receipt and tombstone, and deny forged links.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::super::scaffold::*;
use super::super::support::*;
use crate::retention::*;

#[test]
fn gc_audit_rejects_tombstone_bound_to_pending_receipt() {
    let root = temp_dir("retention-gc-pending-tombstone");
    let fixture = store_passing_plan_fixture(&root, "pending-tombstone");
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
    let pending_receipt_ref = synthetic_label_ref("pending-retention-receipt");
    let tombstone_value = pending_tombstone_value(&fixture, &pending_receipt_ref);
    let tombstone = parse_tombstone(&tombstone_value).expect("parse pending tombstone");
    write_store_value(&tombstone_path(&root, &tombstone.tombstone_ref), &io_value_of(&tombstone.value))
        .expect("write pending tombstone");
    let execution_value = super::forged_execution_value(&super::ForgedExecutionInput {
        decision: "pass",
        subsystem: "ledger-gc",
        action: ACTION_DELETE,
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        apply_ref: Some(&apply.apply_ref),
        plan_ref: Some(&plan.plan_ref),
        recomputed_plan_ref: Some(&plan.plan_ref),
        retention_receipt_ref: apply.retention_receipt_ref.as_deref(),
        tombstone_ref: Some(&tombstone.tombstone_ref),
        diagnostics: &[],
    });
    let execution = parse_gc_execution_gate(&execution_value).expect("parse execution");
    write_store_value(&gc_execute_path(&root, &execution.execution_ref), &io_value_of(&execution.value))
        .expect("write execution");

    let audit = audit_gc_execution(GcAuditInput {
        root: &root,
        execution_ref: &execution.execution_ref,
    })
    .expect("audit forged execution");
    assert_eq!(audit.decision, "deny");
    assert!(
        audit
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "retention-gc-audit-tombstone-receipt-mismatch")
    );
}

/// A well-formed tombstone for the fixture object that names a receipt the store never wrote.
fn pending_tombstone_value(fixture: &PlanFixture, pending_receipt_ref: &str) -> preserves::IOValue {
    crate::preserves_rail::record("retention-tombstone-v1", vec![
        crate::preserves_rail::string(crate::preserves_rail::RETENTION_TOMBSTONE_SCHEMA),
        object_record(&fixture.object_ref, "chunk"),
        crate::preserves_rail::record("class", vec![crate::preserves_rail::string(CLASS_DURABLE_VALUE)]),
        crate::preserves_rail::record("action", vec![crate::preserves_rail::string(ACTION_DELETE)]),
        crate::preserves_rail::record("receipt", vec![crate::preserves_rail::string(pending_receipt_ref)]),
        crate::preserves_rail::record("policy", vec![text_sequence(&fixture.evidence.policy_refs)]),
        crate::preserves_rail::record("evidence", vec![text_sequence(&fixture.evidence.evidence_refs)]),
        crate::preserves_rail::record("public-metadata", vec![crate::preserves_rail::sequence(vec![
            crate::preserves_rail::record("object-kind", vec![crate::preserves_rail::string("chunk")]),
            crate::preserves_rail::record("class", vec![crate::preserves_rail::string(CLASS_DURABLE_VALUE)]),
            crate::preserves_rail::record("content", vec![crate::preserves_rail::string("redacted-or-deleted")]),
        ])]),
        checks_record(&[
            ("audit-visible-tombstone", "pass"),
            ("secret-content-not-leaked", "pass"),
            ("deletion-not-hidden", "pass"),
        ]),
    ])
}

#[test]
fn gc_audit_binds_plan_apply_execution_receipt_and_tombstone() {
    let root = temp_dir("retention-gc-audit-pass");
    let fixture = store_passing_plan_fixture(&root, "audit-pass");
    let plan = store_gc_plan(GcPlanInput {
        root: &root,
        subsystem: "ledger-gc",
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        evidence: &fixture.evidence,
    })
    .expect("store audit plan");
    let apply = apply_gc_plan(GcApplyFromPlanInput {
        root: &root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply audit plan");
    let execution = store_gc_execution_gate(GcExecutionGateInput {
        root: &root,
        subsystem: "ledger-gc",
        action: ACTION_DELETE,
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        apply_ref: Some(&apply.apply_ref),
    })
    .expect("store execution gate");
    assert_eq!(execution.decision, "pass");
    let audit = audit_gc_execution(GcAuditInput {
        root: &root,
        execution_ref: &execution.execution_ref,
    })
    .expect("audit execution");
    assert_eq!(audit.decision, "pass");
    assert_eq!(audit.plan_ref.as_deref(), Some(plan.plan_ref.as_str()));
    assert_eq!(audit.apply_ref.as_deref(), Some(apply.apply_ref.as_str()));
    assert_eq!(audit.execution_ref, execution.execution_ref);
    assert_eq!(audit.retention_receipt_ref, apply.retention_receipt_ref);
    assert_eq!(audit.tombstone_ref, apply.tombstone_ref);
    assert_eq!(store_file_count(&gc_audits_dir(&root)), 1);
    assert_summary_contains(&audit.value, "retention gc audit");
    let lifecycle = evaluate_gc_lifecycle(RetentionGcLifecycleInput {
        plan: Some(&plan),
        apply: Some(&apply),
        execution: Some(&execution),
        audit: Some(&audit),
    });
    assert_eq!(lifecycle.decision, "pass");
}

#[test]
fn gc_audit_and_lifecycle_deny_missing_tombstone_evidence() {
    let root = temp_dir("retention-gc-missing-tombstone");
    let fixture = store_passing_plan_fixture(&root, "missing-tombstone");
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
    assert!(apply.tombstone_ref.is_some());
    let execution_value = super::forged_execution_value(&super::ForgedExecutionInput {
        decision: "pass",
        subsystem: "ledger-gc",
        action: ACTION_DELETE,
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        apply_ref: Some(&apply.apply_ref),
        plan_ref: Some(&plan.plan_ref),
        recomputed_plan_ref: Some(&plan.plan_ref),
        retention_receipt_ref: apply.retention_receipt_ref.as_deref(),
        tombstone_ref: None,
        diagnostics: &[],
    });
    let execution = parse_gc_execution_gate(&execution_value).expect("parse forged execution");
    write_store_value(&gc_execute_path(&root, &execution.execution_ref), &io_value_of(&execution.value))
        .expect("write forged execution");
    let audit = audit_gc_execution(GcAuditInput {
        root: &root,
        execution_ref: &execution.execution_ref,
    })
    .expect("audit forged missing tombstone");
    assert_eq!(audit.decision, "deny");
    assert!(audit.diagnostics.iter().any(|diagnostic| diagnostic == "retention-gc-audit-tombstone-missing"));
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
            .any(|diagnostic| diagnostic == "retention-gc-lifecycle-execution-tombstone-mismatch")
    );
}

#[test]
fn gc_audit_denies_missing_chain_links_without_authority() {
    let root = temp_dir("retention-gc-audit-deny");
    let object_ref = fake_ref("audit-missing-object");
    let execution = store_gc_execution_gate(GcExecutionGateInput {
        root: &root,
        subsystem: "ledger-gc",
        action: ACTION_DELETE,
        object_ref: &object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        apply_ref: None,
    })
    .expect("store denied execution gate");
    let audit = audit_gc_execution(GcAuditInput {
        root: &root,
        execution_ref: &execution.execution_ref,
    })
    .expect("audit missing links");
    assert_eq!(audit.decision, "deny");
    assert!(audit.plan_ref.is_none());
    assert!(audit.apply_ref.is_none());
    assert!(audit.retention_receipt_ref.is_none());
    assert!(audit.tombstone_ref.is_none());
    assert!(audit.diagnostics.iter().any(|diagnostic| diagnostic == "retention-gc-audit-apply-missing"));
    assert!(audit.diagnostics.iter().any(|diagnostic| diagnostic == "retention-gc-audit-plan-missing"));
}
