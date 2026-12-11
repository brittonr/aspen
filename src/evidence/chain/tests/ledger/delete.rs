use super::super::*;

pub(in super::super) fn delete_evidence_for(
    root: &Path,
    label: &str,
    object_ref: &str,
    object_kind: &str,
    retention_class: &str,
) -> crate::custody::DestructiveEvidence {
    let requester_ref = ref_for(&format!("{label}-requester"));
    crate::custody::DestructiveEvidence {
        requester_ref: Some(requester_ref.clone()),
        policy_refs: vec![store_delete_admission(
            root,
            crate::custody::ADMISSION_KIND_POLICY,
            label,
            &requester_ref,
            object_ref,
            object_kind,
            retention_class,
        )],
        authority_refs: vec![store_delete_admission(
            root,
            crate::custody::ADMISSION_KIND_AUTHORITY,
            label,
            &requester_ref,
            object_ref,
            object_kind,
            retention_class,
        )],
        evidence_refs: vec![store_delete_admission(
            root,
            crate::custody::ADMISSION_KIND_SUPPORTING_EVIDENCE,
            label,
            &requester_ref,
            object_ref,
            object_kind,
            retention_class,
        )],
        retained_refs: Vec::new(),
        remote_peer_refs: Vec::new(),
        remote_refs: Vec::new(),
        reference_index_refs: vec![store_delete_admission(
            root,
            crate::custody::ADMISSION_KIND_REFERENCE_INDEX,
            label,
            &requester_ref,
            object_ref,
            object_kind,
            retention_class,
        )],
        remote_gc_refs: Vec::new(),
        remote_clearance_refs: Vec::new(),
        is_reference_index_complete: true,
    }
}

pub(in super::super) fn store_delete_admission(
    root: &Path,
    kind: &str,
    label: &str,
    requester_ref: &str,
    object_ref: &str,
    object_kind: &str,
    retention_class: &str,
) -> String {
    let bound_refs = vec![object_ref.to_string()];
    let diagnostics = vec![format!("{label}-{kind}")];
    crate::custody::store_evidence_admission(root, &crate::custody::EvidenceAdmissionInput {
        kind,
        decision: "pass",
        requester_ref,
        object_ref,
        object_kind,
        retention_class,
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
    object_ref: &str,
    object_kind: &str,
    retention_class: &str,
    evidence: &crate::custody::DestructiveEvidence,
) -> String {
    let plan = crate::custody::store_gc_plan(crate::custody::GcPlanInput {
        root,
        subsystem: "ledger-gc",
        object_ref,
        object_kind,
        retention_class,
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
