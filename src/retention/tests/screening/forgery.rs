//! Forged, mismatched, stale and matching admission refs.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::super::scaffold::*;
use super::super::support::*;
use crate::custody::*;

#[test]
fn destructive_admission_rejects_forged_and_mismatched_refs() {
    let root = temp_dir("retention-admission-forged");
    let requester_ref = fake_ref("requester");
    let object_ref = fake_ref("object");
    let wrong_object_ref = fake_ref("wrong-object");
    let wrong_policy = store_admission_fixture(AdmissionFixtureInput {
        root: &root,
        kind: ADMISSION_KIND_POLICY,
        label: "wrong-policy",
        requester_ref: &requester_ref,
        object_ref: &wrong_object_ref,
        object_kind: "artifact",
        retention_class: CLASS_PUBLIC_ARTIFACT,
        action: ACTION_DELETE,
        remote_refs: &[],
        is_reference_index_complete: true,
        is_current: true,
        revoked_refs: &[],
    });
    let evidence = DestructiveEvidence {
        requester_ref: Some(requester_ref),
        policy_refs: vec![wrong_policy],
        authority_refs: vec![fake_ref("forged-authority")],
        evidence_refs: vec![fake_ref("forged-evidence")],
        retained_refs: Vec::new(),
        remote_peer_refs: Vec::new(),
        remote_refs: Vec::new(),
        reference_index_refs: vec![fake_ref("forged-index")],
        remote_gc_refs: Vec::new(),
        remote_clearance_refs: Vec::new(),
        is_reference_index_complete: true,
    };
    let admission = admit_destructive_evidence(DestructiveAdmissionInput {
        root: &root,
        evidence: &evidence,
        object_ref: &object_ref,
        object_kind: "artifact",
        retention_class: CLASS_PUBLIC_ARTIFACT,
        action: ACTION_DELETE,
    })
    .expect("admission denial");
    assert_eq!(admission.decision, "deny");
    assert!(!admission.has_delete_authority);
    assert!(admission.diagnostics.iter().any(|diagnostic| diagnostic.contains("scope-mismatch")));
    assert!(admission.diagnostics.iter().any(|diagnostic| diagnostic.contains("unreadable")));
}

#[test]
fn destructive_admission_rejects_stale_and_revoked_refs() {
    let root = temp_dir("retention-admission-stale");
    let requester_ref = fake_ref("requester");
    let object_ref = fake_ref("object");
    let scope = Scope {
        root: &root,
        requester_ref: &requester_ref,
        object_ref: &object_ref,
    };
    let stale_authority =
        scope.admit(ADMISSION_KIND_AUTHORITY, Label("stale-authority"), false, &[fake_ref("revocation")]);
    let policy = scope.admit(ADMISSION_KIND_POLICY, Label("policy"), true, &[]);
    let support = scope.admit(ADMISSION_KIND_SUPPORTING_EVIDENCE, Label("support"), true, &[]);
    let index = scope.admit(ADMISSION_KIND_REFERENCE_INDEX, Label("index"), true, &[]);
    let evidence = DestructiveEvidence {
        requester_ref: Some(requester_ref),
        policy_refs: vec![policy],
        authority_refs: vec![stale_authority],
        evidence_refs: vec![support],
        retained_refs: Vec::new(),
        remote_peer_refs: Vec::new(),
        remote_refs: Vec::new(),
        reference_index_refs: vec![index],
        remote_gc_refs: Vec::new(),
        remote_clearance_refs: Vec::new(),
        is_reference_index_complete: true,
    };
    let admission = admit_destructive_evidence(DestructiveAdmissionInput {
        root: &root,
        evidence: &evidence,
        object_ref: &object_ref,
        object_kind: "artifact",
        retention_class: CLASS_PUBLIC_ARTIFACT,
        action: ACTION_DELETE,
    })
    .expect("admission denial");
    assert_eq!(admission.decision, "deny");
    assert!(admission.diagnostics.iter().any(|diagnostic| diagnostic.contains("stale")));
    assert!(admission.diagnostics.iter().any(|diagnostic| diagnostic.contains("revoked")));
}

#[test]
fn destructive_admission_accepts_matching_remote_gc_refs() {
    let root = temp_dir("retention-admission-remote");
    let fixture = store_passing_plan_fixture(&root, "admission-remote");
    let admission = admit_destructive_evidence(DestructiveAdmissionInput {
        root: &root,
        evidence: &fixture.evidence,
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
    })
    .expect("admission pass");
    assert_eq!(admission.decision, "pass");
    assert!(admission.has_delete_authority);
    assert!(admission.has_remote_gc_clearance);
    let evaluation = evaluate(EvaluationInput {
        root: &root,
        object_ref: &fixture.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        requester_ref: &fixture.requester_ref,
        is_reference_index_complete: true,
        retained_refs: &[],
        remote_refs: &fixture.evidence.remote_refs,
        policy_refs: &fixture.evidence.policy_refs,
        evidence_refs: &fixture.evidence.evidence_refs,
        has_delete_authority: admission.has_delete_authority,
        has_remote_gc_clearance: admission.has_remote_gc_clearance,
    })
    .expect("evaluate remote clearance");
    assert_eq!(evaluation.receipt.decision, "pass");
}

/// The requester and object every admission of a freshness case is scoped to.
struct Scope<'a> {
    root: &'a std::path::Path,
    requester_ref: &'a str,
    object_ref: &'a str,
}

struct Label<'a>(&'a str);

impl Scope<'_> {
    /// An `artifact` / public-artifact / delete admission with the given freshness.
    fn admit(&self, kind: &str, label: Label<'_>, is_current: bool, revoked_refs: &[String]) -> String {
        store_admission_fixture(AdmissionFixtureInput {
            root: self.root,
            kind,
            label: label.0,
            requester_ref: self.requester_ref,
            object_ref: self.object_ref,
            object_kind: "artifact",
            retention_class: CLASS_PUBLIC_ARTIFACT,
            action: ACTION_DELETE,
            remote_refs: &[],
            is_reference_index_complete: true,
            is_current,
            revoked_refs,
        })
    }
}
