//! One deterministic pass through every retention artifact the public API writes or derives.

use crate::retention::*;

pub(super) struct Seed {
    pub(super) requester: String,
    pub(super) object: String,
    pub(super) peer: String,
    pub(super) remote: String,
    pub(super) policy: String,
    pub(super) authority: String,
    pub(super) support: String,
    pub(super) index: String,
    pub(super) remote_gc: String,
}

pub(super) fn token(label: &str) -> String {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record("retention-parity-ref", vec![
        crate::preserves_rail::string(label),
    ]))
    .expect("parity ref")
}

fn admission(root: &std::path::Path, kind: &str, requester: &str, object: &str, remote_refs: &[String]) -> String {
    store_evidence_admission(root, &EvidenceAdmissionInput {
        kind,
        decision: "pass",
        requester_ref: requester,
        object_ref: object,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        bound_refs: &[token(kind)],
        retained_refs: &[],
        remote_refs,
        is_reference_index_complete: true,
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
    .expect("store parity admission")
    .admission_ref
}

pub(super) fn seed(root: &std::path::Path) -> Seed {
    let requester = token("requester");
    let object = token("object");
    let remote = token("remote");
    let remote_refs = std::slice::from_ref(&remote);
    Seed {
        policy: admission(root, ADMISSION_KIND_POLICY, &requester, &object, &[]),
        authority: admission(root, ADMISSION_KIND_AUTHORITY, &requester, &object, &[]),
        support: admission(root, ADMISSION_KIND_SUPPORTING_EVIDENCE, &requester, &object, &[]),
        index: admission(root, ADMISSION_KIND_REFERENCE_INDEX, &requester, &object, &[]),
        remote_gc: admission(root, ADMISSION_KIND_REMOTE_GC, &requester, &object, remote_refs),
        peer: token("peer"),
        requester,
        object,
        remote,
    }
}

pub(super) fn request_value(seed: &Seed) -> RemoteGcClearanceRequestInput<'_> {
    RemoteGcClearanceRequestInput {
        requester_ref: &seed.requester,
        peer_ref: &seed.peer,
        object_ref: &seed.object,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        remote_ref: &seed.remote,
        policy_ref: &seed.policy,
        authority_ref: &seed.authority,
        evidence_refs: std::slice::from_ref(&seed.support),
    }
}

pub(super) fn evidence(seed: &Seed, clearance_refs: Vec<String>) -> DestructiveEvidence {
    DestructiveEvidence {
        requester_ref: Some(seed.requester.clone()),
        policy_refs: vec![seed.policy.clone()],
        authority_refs: vec![seed.authority.clone()],
        evidence_refs: vec![seed.support.clone()],
        retained_refs: Vec::new(),
        remote_peer_refs: vec![seed.peer.clone()],
        remote_refs: vec![seed.remote.clone()],
        reference_index_refs: vec![seed.index.clone()],
        remote_gc_refs: vec![seed.remote_gc.clone()],
        remote_clearance_refs: clearance_refs,
        is_reference_index_complete: true,
    }
}

pub(super) fn plan(root: &std::path::Path, seed: &Seed, evidence: &DestructiveEvidence) -> GcPlan {
    store_gc_plan(GcPlanInput {
        root,
        subsystem: "ledger-gc",
        object_ref: &seed.object,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        evidence,
    })
    .expect("store parity plan")
}

pub(super) fn execution(root: &std::path::Path, seed: &Seed, apply_ref: Option<&str>) -> GcExecutionGate {
    store_gc_execution_gate(GcExecutionGateInput {
        root,
        subsystem: "ledger-gc",
        action: ACTION_DELETE,
        object_ref: &seed.object,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        apply_ref,
    })
    .expect("store parity execution gate")
}

pub(super) fn pin(root: &std::path::Path, seed: &Seed, object_kind: &str) -> PinOperation {
    pin_object(root, PinInput {
        object_ref: seed.object.clone(),
        object_kind: object_kind.to_string(),
        retention_class: CLASS_DURABLE_VALUE.to_string(),
        source: SOURCE_OPERATOR_HOLD.to_string(),
        reason: "parity hold".to_string(),
        owner_ref: seed.requester.clone(),
        expiry_ref: None,
        policy_refs: vec![seed.policy.clone()],
        evidence_refs: vec![seed.support.clone()],
        has_authority: true,
    })
    .expect("pin parity object")
}

pub(super) fn evaluation(root: &std::path::Path, seed: &Seed, action: &str) -> Evaluation {
    evaluate(EvaluationInput {
        root,
        object_ref: &seed.object,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action,
        requester_ref: &seed.requester,
        is_reference_index_complete: true,
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: std::slice::from_ref(&seed.policy),
        evidence_refs: std::slice::from_ref(&seed.support),
        has_delete_authority: true,
        has_remote_gc_clearance: true,
    })
    .expect("evaluate parity object")
}

pub(super) fn class_value() -> preserves::IOValue {
    class_profile_value(&ClassProfileInput {
        class_name: CLASS_PRIVATE_SECRET_REF.to_string(),
        minimum_age_seconds: 60,
        maximum_age_seconds: Some(86_400),
        deletion_authority_ref: token("deletion-authority"),
        policy_refs: vec![token("class-policy")],
        has_secret_redaction_hook: false,
        has_remote_gc_plan: false,
        can_compact: true,
    })
    .expect("class profile value")
}
