// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! GC applies: a clean recomputation evaluates and binds the receipt and tombstone; drift and
//! denied plans stop before evaluation.

use super::*;

#[test]
fn apply_passes_and_binds_receipt_and_tombstone() {
    let mut fixture = remote_fixture("apply-pass");
    let (plan, outcome) = stored_apply(&mut fixture);
    assert_eq!(outcome.recomputed, plan);
    let apply = &outcome.apply;
    assert_eq!(apply.decision, "pass");
    assert_eq!(apply.diagnostics, Vec::<String>::new());
    assert_eq!(apply.plan_ref, plan.plan_ref);
    assert_eq!(apply.recomputed_plan_ref, plan.plan_ref);
    let evaluation = outcome.evaluation.as_ref().expect("evaluation");
    assert_eq!(evaluation.receipt.decision, "pass");
    assert_eq!(apply.retention_receipt_ref.as_deref(), Some(evaluation.receipt.receipt_ref.as_str()));
    let tombstone = evaluation.tombstone.as_ref().expect("tombstone");
    assert_eq!(apply.tombstone_ref.as_deref(), Some(tombstone.tombstone_ref.as_str()));
    assert_eq!(tombstone.receipt_ref, evaluation.receipt.receipt_ref);
    let evidence = &fixture.evidence;
    let cited = [
        &evidence.policy_refs,
        &evidence.authority_refs,
        &evidence.evidence_refs,
        &evidence.reference_index_refs,
        &evidence.remote_gc_refs,
        &evidence.remote_clearance_refs,
    ];
    assert_eq!(apply.admission_refs, sorted(cited.into_iter().flatten().cloned().collect()));
    assert_eq!(parse_gc_apply(&apply.value).as_ref(), Ok(apply));
    assert_eq!(read_gc_apply(&fixture.store, &apply.apply_ref).as_ref(), Ok(apply));
}

#[test]
fn apply_reports_plan_drift() {
    let mut fixture = remote_fixture("apply-drift");
    let plan = plan_with(&fixture, &fixture.evidence);
    let index = crate::holds::reach::reference_index_for_object(&fixture.store, &crate::holds::reach::IndexQuery {
        object_ref: &fixture.object_ref,
        object_kind: KIND,
        retained_refs: &[],
        remote_refs: &fixture.evidence.remote_refs,
        is_complete: true,
    })
    .expect("index");
    let evidence_value = destructive_evidence_value(&fixture.evidence).expect("evidence value");
    let forged = gc_plan_value(&GcPlanValueInput {
        decision: "pass",
        subsystem: SUBSYSTEM,
        action: ACTION_DELETE,
        object_ref: &fixture.object_ref,
        object_kind: KIND,
        retention_class: CLASS_DURABLE_VALUE,
        requester_ref: plan.requester_ref.as_deref(),
        index: &index,
        evidence_value: &evidence_value,
        gates: &plan.gates[..plan.gates.len() - 1],
        diagnostics: &[],
    })
    .expect("forged plan value");
    let forged_ref = fixture.store.insert(Directory::GcPlans, &forged);
    let outcome = apply_gc_plan(&fixture.store, &forged_ref).expect("apply forged plan");
    assert_eq!(outcome.recomputed.plan_ref, plan.plan_ref);
    assert_eq!(outcome.evaluation, None);
    assert_eq!(outcome.apply.decision, "deny");
    assert_eq!(outcome.apply.diagnostics, texts(&["retention-gc-apply-plan-drift"]));
    assert_eq!(outcome.apply.retention_receipt_ref, None);
    assert_eq!(outcome.apply.tombstone_ref, None);
}

#[test]
fn apply_denies_a_denied_plan_before_evaluation() {
    let mut fixture = local_fixture("apply-denied");
    fixture.evidence.authority_refs.clear();
    let (plan, outcome) = stored_apply(&mut fixture);
    assert_eq!(plan.decision, "deny");
    assert_eq!(outcome.evaluation, None);
    assert_eq!(outcome.apply.decision, "deny");
    assert_eq!(
        outcome.apply.diagnostics,
        texts(&[
            "delete-authority-missing",
            "retention-gc-apply-admission-not-pass",
            "retention-gc-apply-plan-not-pass",
            "retention-gc-apply-recomputed-plan-not-pass",
        ])
    );
}
