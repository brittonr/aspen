//! GC plans list their gates, bind the requester, and never stand in for clearance.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::super::scaffold::*;
use super::super::support::*;
use crate::retention::*;

#[test]
fn gc_plan_lists_gates_and_avoids_receipts_or_tombstones() {
    let root = temp_dir("retention-gc-plan-pass");
    let fixture = store_passing_plan_fixture(&root, "plan-pass");
    let plan = store_gc_plan(GcPlanInput {
        root: &root,
        subsystem: "chunk-gc",
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        evidence: &fixture.evidence,
    })
    .expect("store plan");
    assert_eq!(plan.decision, "pass");
    assert_eq!(store_file_count(&receipts_dir(&root)), 0);
    assert_eq!(store_file_count(&tombstones_dir(&root)), 0);
    assert_eq!(store_file_count(&gc_plans_dir(&root)), 1);
    let gate_names = plan.gates.iter().map(|gate| gate.name.as_str()).collect::<Vec<_>>();
    assert!(gate_names.contains(&"policy"));
    assert!(gate_names.contains(&"authority"));
    assert!(gate_names.contains(&"reference-index"));
    assert!(gate_names.contains(&"remote-gc"));
    assert!(gate_names.contains(&"remote-clearance"));
    let parsed = parse_gc_plan(&plan.value).expect("parse plan");
    assert_eq!(parsed.plan_ref, plan.plan_ref);
}

#[test]
fn gc_plan_rejects_requester_evidence_mismatch() {
    let root = temp_dir("retention-gc-plan-requester-mismatch");
    let fixture = store_passing_plan_fixture(&root, "plan-requester-mismatch");
    let plan = store_gc_plan(GcPlanInput {
        root: &root,
        subsystem: "ledger-gc",
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        evidence: &fixture.evidence,
    })
    .expect("store requester-bound plan");
    let mut mismatched_evidence = fixture.evidence.clone();
    mismatched_evidence.requester_ref = Some(fake_ref("wrong-plan-requester"));
    let evidence_value = destructive_evidence_value(&mismatched_evidence).expect("mismatched evidence value");
    let evidence_value = crate::preserves_rail::packed_from_iovalue(&evidence_value).expect("packed evidence value");
    let index = reference_index_for_object(ReferenceIndexForObjectInput {
        root: &root,
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retained_refs: &fixture.evidence.retained_refs,
        remote_refs: &fixture.evidence.remote_refs,
        is_complete: fixture.evidence.is_reference_index_complete,
    })
    .expect("reference index");
    let tampered = gc_plan_value(&GcPlanValueInput {
        decision: &plan.decision,
        subsystem: &plan.subsystem,
        action: &plan.action,
        object_ref: &plan.object_ref,
        object_kind: &plan.object_kind,
        retention_class: &plan.retention_class,
        requester_ref: plan.requester_ref.as_deref(),
        index: &index,
        evidence_value: &evidence_value,
        gates: &plan.gates,
        diagnostics: &plan.diagnostics,
    })
    .expect("tampered plan value");
    let error = parse_gc_plan(&tampered).expect_err("requester mismatch must fail closed");
    assert!(format!("{error}").contains("requester evidence mismatch"));
}

#[test]
fn gc_plan_denies_missing_clearance_and_is_not_clearance() {
    let root = temp_dir("retention-gc-plan-deny");
    let fixture = store_passing_plan_fixture(&root, "plan-deny");
    let mut evidence = fixture.evidence.clone();
    evidence.remote_clearance_refs.clear();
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
    assert!(plan.diagnostics.iter().any(|diagnostic| diagnostic == "remote-clearance-evidence-missing"));
    let mut plan_as_clearance = evidence;
    plan_as_clearance.remote_clearance_refs = vec![plan.plan_ref];
    let admission = admit_destructive_evidence(DestructiveAdmissionInput {
        root: &root,
        evidence: &plan_as_clearance,
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
    })
    .expect("plan ref is not clearance");
    assert_eq!(admission.decision, "deny");
    assert!(admission.diagnostics.iter().any(|diagnostic| diagnostic.contains("remote-clearance-unreadable")));
}
