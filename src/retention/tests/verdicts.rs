//! Pins, reference proofs, holds and tombstones decide retention evaluation.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use super::support::*;
use crate::retention::*;

#[test]
fn pinned_objects_are_not_delete_eligible_until_unpinned() {
    // r[verify molten.chunk_store.cap_std_conversion_validation]
    let root_path =
        crate::test_support::process_workspace("retention_pinned").expect("create isolated retention workspace");
    let root = CapabilityRetentionRoot::open(&root_path).expect("open retention capability root");
    let object_ref = fake_ref("object");
    let owner_ref = fake_ref("owner");
    let policy_refs = vec![fake_ref("policy")];
    let evidence_refs = vec![fake_ref("evidence")];
    let pin = pin_object_with_root(&root, PinInput {
        object_ref: object_ref.clone(),
        object_kind: "artifact".to_string(),
        retention_class: CLASS_PUBLIC_ARTIFACT.to_string(),
        source: SOURCE_ARTIFACT.to_string(),
        reason: "installed artifact".to_string(),
        owner_ref: owner_ref.clone(),
        expiry_ref: None,
        policy_refs: policy_refs.clone(),
        evidence_refs: evidence_refs.clone(),
        has_authority: true,
    })
    .expect("pin");
    let denied = evaluate_with_root(EvaluationInput {
        root: &root,
        object_ref: &object_ref,
        object_kind: "artifact",
        retention_class: CLASS_PUBLIC_ARTIFACT,
        action: ACTION_DELETE,
        requester_ref: &owner_ref,
        is_reference_index_complete: true,
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: &policy_refs,
        evidence_refs: &evidence_refs,
        has_delete_authority: true,
        has_remote_gc_clearance: true,
    })
    .expect("deny delete");
    assert_eq!(denied.receipt.decision, "deny");
    assert!(denied.receipt.diagnostics.iter().any(|diagnostic| diagnostic == "active-pins-present"));
    let unpin = unpin_object_with_root(UnpinObjectInput {
        root: &root,
        pin_ref: &pin.pin.pin_ref,
        requester_ref: &owner_ref,
        policy_refs: &policy_refs,
        evidence_refs: &evidence_refs,
        has_authority: true,
    })
    .expect("unpin");
    assert_eq!(unpin.decision, "pass");
    let allowed = evaluate_with_root(EvaluationInput {
        root: &root,
        object_ref: &object_ref,
        object_kind: "artifact",
        retention_class: CLASS_PUBLIC_ARTIFACT,
        action: ACTION_TOMBSTONE,
        requester_ref: &owner_ref,
        is_reference_index_complete: true,
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: &policy_refs,
        evidence_refs: &evidence_refs,
        has_delete_authority: true,
        has_remote_gc_clearance: true,
    })
    .expect("allow tombstone");
    assert_eq!(allowed.receipt.decision, "pass");
    assert!(allowed.tombstone.is_some());
}

#[test]
fn incomplete_reference_proof_denies_gc() {
    let root = temp_dir("retention-incomplete");
    let object_ref = fake_ref("object");
    let requester_ref = fake_ref("requester");
    let policy_refs = vec![fake_ref("policy")];
    let receipt = evaluate(EvaluationInput {
        root: &root,
        object_ref: &object_ref,
        object_kind: "receipt",
        retention_class: CLASS_AUDIT_RECEIPT,
        action: ACTION_DELETE,
        requester_ref: &requester_ref,
        is_reference_index_complete: false,
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: &policy_refs,
        evidence_refs: &[],
        has_delete_authority: true,
        has_remote_gc_clearance: true,
    })
    .expect("incomplete deny")
    .receipt;
    assert_eq!(receipt.decision, "deny");
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic == "incomplete-reference-proof"));
}

#[test]
fn retained_dependencies_and_legal_holds_deny_deletion() {
    let root = temp_dir("retention-retained");
    let object_ref = fake_ref("object");
    let requester_ref = fake_ref("requester");
    let policy_refs = vec![fake_ref("policy")];
    let retained_refs = vec![fake_ref("receipt-dependency")];
    let retained = evaluate(EvaluationInput {
        root: &root,
        object_ref: &object_ref,
        object_kind: "receipt",
        retention_class: CLASS_AUDIT_RECEIPT,
        action: ACTION_DELETE,
        requester_ref: &requester_ref,
        is_reference_index_complete: true,
        retained_refs: &retained_refs,
        remote_refs: &[],
        policy_refs: &policy_refs,
        evidence_refs: &[],
        has_delete_authority: true,
        has_remote_gc_clearance: true,
    })
    .expect("retained deny");
    assert_eq!(retained.receipt.decision, "deny");
    let legal = evaluate(EvaluationInput {
        root: &root,
        object_ref: &object_ref,
        object_kind: "receipt",
        retention_class: CLASS_LEGAL_HOLD,
        action: ACTION_DELETE,
        requester_ref: &requester_ref,
        is_reference_index_complete: true,
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: &policy_refs,
        evidence_refs: &[],
        has_delete_authority: true,
        has_remote_gc_clearance: true,
    })
    .expect("legal deny");
    assert_eq!(legal.receipt.decision, "deny");
}

#[test]
fn tombstone_summary_preserves_audit_without_secret_content() {
    let root = temp_dir("retention-tombstone");
    let object_ref = fake_ref("secret-object");
    let requester_ref = fake_ref("requester");
    let policy_refs = vec![fake_ref("policy")];
    let evidence_refs = vec![fake_ref("redaction")];
    let evaluation = evaluate(EvaluationInput {
        root: &root,
        object_ref: &object_ref,
        object_kind: "encrypted-ref",
        retention_class: CLASS_PRIVATE_SECRET_REF,
        action: ACTION_REDACT,
        requester_ref: &requester_ref,
        is_reference_index_complete: true,
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: &policy_refs,
        evidence_refs: &evidence_refs,
        has_delete_authority: true,
        has_remote_gc_clearance: true,
    })
    .expect("redact");
    let tombstone = evaluation.tombstone.expect("tombstone");
    let text = crate::preserves_rail::to_text(&io_value_of(&tombstone.value)).expect("text");
    assert!(text.contains("redacted-or-deleted"));
    assert!(!text.contains("plaintext"));
    let summary = summary(&tombstone.value).expect("summary");
    assert!(summary.contains("retention tombstone"));
}

#[test]
fn hegel_like_no_dangling_retained_ref_and_deny_on_incomplete_proof() {
    for count in 0..8_u64 {
        let root = temp_dir("retention-hegel-like");
        let object_ref = fake_ref(&format!("object-{count}"));
        let requester_ref = fake_ref("requester");
        let policy_refs = vec![fake_ref("policy")];
        let evidence_refs = vec![fake_ref("evidence")];
        let retained_refs = (0..count).map(|index| fake_ref(&format!("retained-{count}-{index}"))).collect::<Vec<_>>();
        let evaluation = evaluate(EvaluationInput {
            root: &root,
            object_ref: &object_ref,
            object_kind: "audit-receipt",
            retention_class: CLASS_AUDIT_RECEIPT,
            action: ACTION_DELETE,
            requester_ref: &requester_ref,
            is_reference_index_complete: count % 2 == 0,
            retained_refs: &retained_refs,
            remote_refs: &[],
            policy_refs: &policy_refs,
            evidence_refs: &evidence_refs,
            has_delete_authority: true,
            has_remote_gc_clearance: true,
        })
        .expect("evaluate");
        if count == 0 {
            assert_eq!(evaluation.receipt.decision, "pass");
        } else {
            assert_eq!(evaluation.receipt.decision, "deny");
        }
    }
}
