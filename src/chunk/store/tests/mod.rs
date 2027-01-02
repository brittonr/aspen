mod basics;
mod depot;
mod fanout;
mod indexing;
mod sealing;
mod transfer;

fn test_chunk_path(root: &std::path::Path, chunk_ref: &str) -> crate::failures::Result<std::path::PathBuf> {
    Ok(root.join("chunks").join(crate::blocks::tree::layout::filename_for_ref(chunk_ref)?))
}

fn test_manifest_path(root: &std::path::Path, manifest_ref: &str) -> crate::failures::Result<std::path::PathBuf> {
    Ok(root.join("manifests").join(crate::blocks::tree::layout::filename_for_ref(manifest_ref)?))
}

fn gc_apply_refs(
    root: &std::path::Path,
    manifest_refs: &[String],
    chunk_refs: &[String],
    evidence: &crate::custody::DestructiveEvidence,
) -> Vec<String> {
    let mut apply_refs = Vec::with_capacity(manifest_refs.len() + chunk_refs.len());
    for manifest_ref in manifest_refs {
        let plan = crate::custody::store_gc_plan(crate::custody::GcPlanInput {
            root,
            subsystem: "chunk-gc",
            object_ref: manifest_ref,
            object_kind: "chunk-manifest",
            retention_class: crate::custody::CLASS_PUBLIC_ARTIFACT,
            action: crate::custody::ACTION_DELETE,
            evidence,
        })
        .expect("store manifest GC plan");
        apply_refs.push(
            crate::custody::apply_gc_plan(crate::custody::GcApplyFromPlanInput {
                root,
                plan_ref: &plan.plan_ref,
            })
            .expect("apply manifest GC plan")
            .apply_ref,
        );
    }
    for chunk_ref in chunk_refs {
        let plan = crate::custody::store_gc_plan(crate::custody::GcPlanInput {
            root,
            subsystem: "chunk-gc",
            object_ref: chunk_ref,
            object_kind: "chunk",
            retention_class: crate::custody::CLASS_DURABLE_VALUE,
            action: crate::custody::ACTION_DELETE,
            evidence,
        })
        .expect("store chunk GC plan");
        apply_refs.push(
            crate::custody::apply_gc_plan(crate::custody::GcApplyFromPlanInput {
                root,
                plan_ref: &plan.plan_ref,
            })
            .expect("apply chunk GC plan")
            .apply_ref,
        );
    }
    assert_eq!(apply_refs.len(), manifest_refs.len().saturating_add(chunk_refs.len()));
    assert!(apply_refs.iter().all(|reference| !reference.is_empty()));
    apply_refs
}

fn retention_evidence(root: &std::path::Path, label: &str) -> crate::custody::DestructiveEvidence {
    let requester_ref = chunk_test_ref("requester", crate::codec::FieldLabel(label));
    let mut buckets = AdmissionBuckets::default();
    for manifest_ref in crate::blocks::list_manifest_refs(root).expect("list manifests for retention evidence") {
        push_admissions(
            root,
            AdmissionTarget {
                label,
                requester_ref: &requester_ref,
                object_ref: &manifest_ref,
                object_kind: "chunk-manifest",
                retention_class: crate::custody::CLASS_PUBLIC_ARTIFACT,
            },
            &mut buckets,
        );
    }
    for chunk_ref in crate::blocks::list_chunk_refs(root).expect("list chunks for retention evidence") {
        push_admissions(
            root,
            AdmissionTarget {
                label,
                requester_ref: &requester_ref,
                object_ref: &chunk_ref,
                object_kind: "chunk",
                retention_class: crate::custody::CLASS_DURABLE_VALUE,
            },
            &mut buckets,
        );
    }
    assert!(!requester_ref.is_empty());
    assert_eq!(buckets.policy_refs.len(), buckets.authority_refs.len());
    crate::custody::DestructiveEvidence {
        requester_ref: Some(requester_ref),
        policy_refs: buckets.policy_refs,
        authority_refs: buckets.authority_refs,
        evidence_refs: buckets.evidence_refs,
        retained_refs: Vec::new(),
        remote_peer_refs: Vec::new(),
        remote_refs: Vec::new(),
        reference_index_refs: buckets.reference_index_refs,
        remote_gc_refs: Vec::new(),
        remote_clearance_refs: Vec::new(),
        is_reference_index_complete: true,
    }
}

#[derive(Default)]
struct AdmissionBuckets {
    policy_refs: Vec<String>,
    authority_refs: Vec<String>,
    evidence_refs: Vec<String>,
    reference_index_refs: Vec<String>,
}

#[derive(Clone, Copy)]
struct AdmissionTarget<'a> {
    label: &'a str,
    requester_ref: &'a str,
    object_ref: &'a str,
    object_kind: &'a str,
    retention_class: &'a str,
}

fn push_admissions(root: &std::path::Path, target: AdmissionTarget<'_>, buckets: &mut AdmissionBuckets) {
    buckets.policy_refs.push(admission(root, crate::custody::ADMISSION_KIND_POLICY, target, &[], true));
    buckets
        .authority_refs
        .push(admission(root, crate::custody::ADMISSION_KIND_AUTHORITY, target, &[], true));
    buckets
        .evidence_refs
        .push(admission(root, crate::custody::ADMISSION_KIND_SUPPORTING_EVIDENCE, target, &[], true));
    buckets.reference_index_refs.push(admission(
        root,
        crate::custody::ADMISSION_KIND_REFERENCE_INDEX,
        target,
        &[],
        true,
    ));
}

fn admission(
    root: &std::path::Path,
    kind: &str,
    target: AdmissionTarget<'_>,
    remote_refs: &[String],
    is_reference_index_complete: bool,
) -> String {
    crate::custody::store_evidence_admission(root, &crate::custody::EvidenceAdmissionInput {
        kind,
        decision: "pass",
        requester_ref: target.requester_ref,
        object_ref: target.object_ref,
        object_kind: target.object_kind,
        retention_class: target.retention_class,
        action: crate::custody::ACTION_DELETE,
        bound_refs: &[chunk_test_ref(kind, crate::codec::FieldLabel(target.label))],
        retained_refs: &[],
        remote_refs,
        is_reference_index_complete,
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
    .expect("store retention admission")
    .admission_ref
}

fn chunk_test_ref(kind: &str, label: crate::codec::FieldLabel<'_>) -> String {
    crate::codec::canonical_hash(&crate::codec::record("chunk-test-ref", vec![
        crate::codec::string(kind),
        crate::codec::string(label.0),
    ]))
    .expect("chunk test ref")
}

fn temp_dir(label: &str) -> crate::test_support::ProcessWorkspace {
    crate::test_support::process_workspace(label).expect("create isolated chunk workspace")
}
