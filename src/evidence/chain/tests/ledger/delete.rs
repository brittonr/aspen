use super::super::*;

pub(in super::super) struct DeleteTarget<'a> {
    pub label: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
}

pub(in super::super) struct DeleteAdmissionInput<'a> {
    pub root: &'a Path,
    pub kind: &'a str,
    pub requester_ref: &'a str,
    pub target: &'a DeleteTarget<'a>,
}

pub(in super::super) fn delete_evidence_for(
    root: &Path,
    target: &DeleteTarget<'_>,
) -> crate::custody::DestructiveEvidence {
    let requester_ref = ref_for(&format!("{}-requester", target.label));
    debug_assert!(!target.label.is_empty());
    debug_assert!(!requester_ref.is_empty());
    crate::custody::DestructiveEvidence {
        requester_ref: Some(requester_ref.clone()),
        policy_refs: vec![store_delete_admission(&DeleteAdmissionInput {
            root,
            kind: crate::custody::ADMISSION_KIND_POLICY,
            requester_ref: &requester_ref,
            target,
        })],
        authority_refs: vec![store_delete_admission(&DeleteAdmissionInput {
            root,
            kind: crate::custody::ADMISSION_KIND_AUTHORITY,
            requester_ref: &requester_ref,
            target,
        })],
        evidence_refs: vec![store_delete_admission(&DeleteAdmissionInput {
            root,
            kind: crate::custody::ADMISSION_KIND_SUPPORTING_EVIDENCE,
            requester_ref: &requester_ref,
            target,
        })],
        retained_refs: Vec::new(),
        remote_peer_refs: Vec::new(),
        remote_refs: Vec::new(),
        reference_index_refs: vec![store_delete_admission(&DeleteAdmissionInput {
            root,
            kind: crate::custody::ADMISSION_KIND_REFERENCE_INDEX,
            requester_ref: &requester_ref,
            target,
        })],
        remote_gc_refs: Vec::new(),
        remote_clearance_refs: Vec::new(),
        is_reference_index_complete: true,
    }
}

pub(in super::super) fn store_delete_admission(input: &DeleteAdmissionInput<'_>) -> String {
    debug_assert!(!input.requester_ref.is_empty());
    debug_assert!(!input.target.object_ref.is_empty());
    let bound_refs = vec![input.target.object_ref.to_string()];
    let diagnostics = vec![format!("{}-{}", input.target.label, input.kind)];
    crate::custody::store_evidence_admission(input.root, &crate::custody::EvidenceAdmissionInput {
        kind: input.kind,
        decision: "pass",
        requester_ref: input.requester_ref,
        object_ref: input.target.object_ref,
        object_kind: input.target.object_kind,
        retention_class: input.target.retention_class,
        action: crate::custody::ACTION_DELETE,
        bound_refs: &bound_refs,
        retained_refs: &[],
        remote_refs: &[],
        is_reference_index_complete: true,
        is_current: true,
        revoked_refs: &[],
        diagnostics: &diagnostics,
    })
    .expect("store delete evidence admission")
    .admission_ref
}

pub(in super::super) fn delete_apply_ref_for(
    root: &Path,
    target: &DeleteTarget<'_>,
    evidence: &crate::custody::DestructiveEvidence,
) -> String {
    let plan = crate::custody::store_gc_plan(crate::custody::GcPlanInput {
        root,
        subsystem: "ledger-gc",
        object_ref: target.object_ref,
        object_kind: target.object_kind,
        retention_class: target.retention_class,
        action: crate::custody::ACTION_DELETE,
        evidence,
    })
    .expect("store unanchored GC plan");
    crate::custody::apply_gc_plan(crate::custody::GcApplyFromPlanInput {
        root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply unanchored GC plan")
    .apply_ref
}
