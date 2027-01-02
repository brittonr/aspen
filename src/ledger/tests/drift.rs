use super::*;

#[test]
fn gc_rejects_drift_after_apply_before_removal() {
    let root = temp_dir("ledger-execution-drift");
    let artifact = crate::codec::parse_text("<example \"drift\">").expect("parse artifact");
    let imported = import_artifact(&root, &artifact).expect("import artifact");
    let retention_class = retention_class(&imported.artifact_kind);
    let retention_evidence = retention_evidence(&root, RetentionEvidenceSpec {
        label: "drift",
        imported: &imported,
        retention_class,
        action: crate::custody::ACTION_DELETE,
    });
    let apply_refs = vec![apply_ref_for(&root, ApplyRefSpec {
        subsystem: "ledger-gc",
        imported: &imported,
        retention_class,
        evidence: &retention_evidence,
    })];
    crate::custody::pin_object(&root, crate::custody::PinInput {
        object_ref: imported.artifact_ref.clone(),
        object_kind: imported.artifact_kind.clone(),
        retention_class: retention_class.to_string(),
        source: crate::custody::SOURCE_OPERATOR_HOLD.to_string(),
        reason: "post-apply drift".to_string(),
        owner_ref: test_ref(TestRefKind("owner"), "drift"),
        expiry_ref: None,
        policy_refs: vec![test_ref(TestRefKind("pin-policy"), "drift")],
        evidence_refs: vec![test_ref(TestRefKind("pin-evidence"), "drift")],
        has_authority: true,
    })
    .expect("post-apply retention pin");
    let gc = gc(&root, GcInput {
        dry_run: false,
        retention_evidence: &retention_evidence,
        apply_refs: &apply_refs,
    })
    .expect("gc denied after drift");
    assert_eq!(gc.decision, "deny");
    assert!(gc.removed_refs.is_empty());
    assert_eq!(read_artifact(&root, &imported.artifact_ref).expect("read artifact"), artifact);
    assert!(!gc.execution_gate_refs.is_empty());
}

#[test]
fn detects_corrupted_content_bytes() {
    let root = temp_dir("ledger-corrupt");
    let artifact = crate::codec::parse_text("<example \"ok\">").expect("parse artifact");
    let imported = import_artifact(&root, &artifact).expect("import artifact");
    std::fs::write(content_path(&root, &imported.artifact_ref).expect("content path"), b"not preserves")
        .expect("corrupt artifact");
    let error = read_artifact(&root, &imported.artifact_ref).expect_err("corruption fails");
    assert!(["Preserves", "hash mismatch"].iter().any(|needle| error.to_string().contains(needle)));
}

pub(super) struct PeerCase {
    peer: String,
    remote: String,
}

pub(super) struct PeerGateSpec<'a> {
    pub(super) label: &'a str,
    pub(super) imported: &'a Import,
    pub(super) retention_class: &'a str,
}

pub(super) struct ApplyRefSpec<'a> {
    pub(super) subsystem: &'a str,
    pub(super) imported: &'a Import,
    pub(super) retention_class: &'a str,
    pub(super) evidence: &'a crate::custody::DestructiveEvidence,
}

pub(super) struct RetentionEvidenceSpec<'a> {
    pub(super) label: &'a str,
    pub(super) imported: &'a Import,
    pub(super) retention_class: &'a str,
    pub(super) action: &'a str,
}

struct AdmissionSpec<'a> {
    kind: &'a str,
    label: &'a str,
    requester_ref: &'a str,
    imported: &'a Import,
    retention_class: &'a str,
    action: &'a str,
    remote_refs: &'a [String],
    is_reference_index_complete: bool,
}

pub(super) struct TestRefKind<'a>(pub(super) &'a str);

pub(super) fn add_peer_gate(
    root: &std::path::Path,
    spec: PeerGateSpec<'_>,
    evidence: &mut crate::custody::DestructiveEvidence,
) -> PeerCase {
    let peer = PeerCase {
        peer: test_ref(TestRefKind("remote-peer"), spec.label),
        remote: test_ref(TestRefKind("remote-cache"), spec.label),
    };
    evidence.remote_peer_refs = vec![peer.peer.clone()];
    evidence.remote_refs = vec![peer.remote.clone()];
    evidence.remote_gc_refs = vec![store_admission(root, AdmissionSpec {
        kind: crate::custody::ADMISSION_KIND_REMOTE_GC,
        label: spec.label,
        requester_ref: evidence.requester_ref.as_deref().expect("requester"),
        imported: spec.imported,
        retention_class: spec.retention_class,
        action: crate::custody::ACTION_DELETE,
        remote_refs: &evidence.remote_refs,
        is_reference_index_complete: true,
    })];
    peer
}

pub(super) fn store_peer_pass(
    root: &std::path::Path,
    imported: &Import,
    retention_class: &str,
    evidence: &crate::custody::DestructiveEvidence,
    peer: &PeerCase,
) -> String {
    crate::custody::store_remote_gc_clearance(root, &crate::custody::RemoteGcClearanceInput {
        decision: "pass",
        requester_ref: evidence.requester_ref.as_deref().expect("requester"),
        peer_ref: &peer.peer,
        object_ref: &imported.artifact_ref,
        object_kind: &imported.artifact_kind,
        retention_class,
        action: crate::custody::ACTION_DELETE,
        remote_ref: &peer.remote,
        policy_ref: &evidence.policy_refs[0],
        authority_ref: &evidence.authority_refs[0],
        evidence_refs: &evidence.evidence_refs,
        retained_refs: &[],
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
    .expect("store remote clearance")
    .clearance_ref
}

pub(super) fn apply_ref_for(root: &std::path::Path, spec: ApplyRefSpec<'_>) -> String {
    let plan = crate::custody::store_gc_plan(crate::custody::GcPlanInput {
        root,
        subsystem: spec.subsystem,
        object_ref: &spec.imported.artifact_ref,
        object_kind: &spec.imported.artifact_kind,
        retention_class: spec.retention_class,
        action: crate::custody::ACTION_DELETE,
        evidence: spec.evidence,
    })
    .expect("store ledger GC plan");
    crate::custody::apply_gc_plan(crate::custody::GcApplyFromPlanInput {
        root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply ledger GC plan")
    .apply_ref
}

pub(super) fn retention_evidence(
    root: &std::path::Path,
    spec: RetentionEvidenceSpec<'_>,
) -> crate::custody::DestructiveEvidence {
    let requester_ref = test_ref(TestRefKind("requester"), spec.label);
    let admit = |kind| {
        vec![store_admission(root, AdmissionSpec {
            kind,
            label: spec.label,
            requester_ref: &requester_ref,
            imported: spec.imported,
            retention_class: spec.retention_class,
            action: spec.action,
            remote_refs: &[],
            is_reference_index_complete: true,
        })]
    };
    let policy_refs = admit(crate::custody::ADMISSION_KIND_POLICY);
    let authority_refs = admit(crate::custody::ADMISSION_KIND_AUTHORITY);
    let evidence_refs = admit(crate::custody::ADMISSION_KIND_SUPPORTING_EVIDENCE);
    let reference_index_refs = admit(crate::custody::ADMISSION_KIND_REFERENCE_INDEX);
    debug_assert!(!requester_ref.is_empty());
    debug_assert_eq!(policy_refs.len(), 1);
    crate::custody::DestructiveEvidence {
        requester_ref: Some(requester_ref),
        policy_refs,
        authority_refs,
        evidence_refs,
        retained_refs: Vec::new(),
        remote_peer_refs: Vec::new(),
        remote_refs: Vec::new(),
        reference_index_refs,
        remote_gc_refs: Vec::new(),
        remote_clearance_refs: Vec::new(),
        is_reference_index_complete: true,
    }
}

pub(super) fn retention_evidence_without_authority(
    root: &std::path::Path,
    spec: RetentionEvidenceSpec<'_>,
) -> crate::custody::DestructiveEvidence {
    let mut evidence = retention_evidence(root, spec);
    evidence.authority_refs.clear();
    evidence
}

pub(super) fn retention_evidence_without_policy_evidence(
    root: &std::path::Path,
    spec: RetentionEvidenceSpec<'_>,
) -> crate::custody::DestructiveEvidence {
    let mut evidence = retention_evidence(root, spec);
    evidence.policy_refs.clear();
    evidence.evidence_refs.clear();
    evidence
}

fn store_admission(root: &std::path::Path, spec: AdmissionSpec<'_>) -> String {
    crate::custody::store_evidence_admission(root, &crate::custody::EvidenceAdmissionInput {
        kind: spec.kind,
        decision: "pass",
        requester_ref: spec.requester_ref,
        object_ref: &spec.imported.artifact_ref,
        object_kind: &spec.imported.artifact_kind,
        retention_class: spec.retention_class,
        action: spec.action,
        bound_refs: &[test_ref(TestRefKind(spec.kind), spec.label)],
        retained_refs: &[],
        remote_refs: spec.remote_refs,
        is_reference_index_complete: spec.is_reference_index_complete,
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
    .expect("store retention admission")
    .admission_ref
}

pub(super) fn test_ref(kind: TestRefKind<'_>, label: &str) -> String {
    crate::codec::canonical_hash(&crate::codec::record("ledger-test-ref", vec![
        crate::codec::string(kind.0),
        crate::codec::string(label),
    ]))
    .expect("ledger test ref")
}

pub(super) fn temp_dir(name: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_temp_dirs();
    static TEMP_DIR_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nonce = TEMP_DIR_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{name}-{}-{nonce}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}
