// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! Evaluations: denial reasons, receipts, tombstones, and tombstone reads.

use super::*;

struct EvalTarget<'a> {
    object_ref: &'a str,
    action: &'a str,
}

fn evaluation<'a>(target: EvalTarget<'a>, refs: &'a [String]) -> EvaluationInput<'a> {
    EvaluationInput {
        object_ref: target.object_ref,
        object_kind: KIND,
        retention_class: CLASS_PRIVATE_SECRET_REF,
        action: target.action,
        requester_ref: target.object_ref,
        is_reference_index_complete: true,
        retained_refs: &[],
        remote_refs: &[],
        policy_refs: refs,
        evidence_refs: refs,
        has_delete_authority: true,
        has_remote_gc_clearance: true,
    }
}

#[test]
fn evaluate_denies_while_a_pin_is_active() {
    let mut store = MemoryStore::default();
    let pin = stored_pin(&mut store, &pin_input("active", true));
    let refs = vec![token("policy")];
    let outcome = evaluate(
        &store,
        &evaluation(
            EvalTarget {
                object_ref: &pin.object_ref,
                action: ACTION_DELETE,
            },
            &refs,
        ),
    )
    .expect("evaluate");
    assert_eq!(outcome.receipt.decision, "deny");
    assert_eq!(outcome.receipt.diagnostics, ["active-pins-present"]);
    assert_eq!(outcome.receipt.pin_refs, [pin.pin_ref]);
    assert_eq!(outcome.tombstone, None);
}

#[test]
fn passing_destructive_evaluation_issues_an_indexed_tombstone() {
    let mut store = MemoryStore::default();
    let object_ref = token("deleted-object");
    let refs = vec![token("policy")];
    let outcome = evaluate(
        &store,
        &evaluation(
            EvalTarget {
                object_ref: &object_ref,
                action: ACTION_TOMBSTONE,
            },
            &refs,
        ),
    )
    .expect("evaluate");
    assert_eq!(outcome.receipt.decision, "pass");
    assert_eq!(outcome.receipt.tombstone_ref, None);
    let tombstone = outcome.tombstone.expect("tombstone");
    assert_eq!(tombstone.receipt_ref, outcome.receipt.receipt_ref);
    let tombstone_ref = store.insert(Directory::Tombstones, &tombstone.value);
    assert_eq!(tombstone_ref, tombstone.tombstone_ref);
    let other = evaluate(
        &store,
        &evaluation(
            EvalTarget {
                object_ref: &refs[0],
                action: ACTION_DELETE,
            },
            &refs,
        ),
    )
    .expect("other evaluation");
    store.insert(Directory::Tombstones, &other.tombstone.expect("other tombstone").value);
    assert_eq!(
        tombstone_refs_for_object(&store, &object_ref).expect("tombstones"),
        std::slice::from_ref(&tombstone_ref)
    );
    let index = reference_index_for_object(&store, &query(&object_ref)).expect("index");
    assert_eq!(index.tombstone_refs, std::slice::from_ref(&tombstone_ref));
    assert_eq!(read_tombstone(&store, &tombstone_ref), Ok(tombstone));
}

#[test]
fn non_destructive_pass_issues_no_tombstone() {
    let store = MemoryStore::default();
    let object_ref = token("kept-object");
    let refs = vec![token("policy")];
    let outcome = evaluate(
        &store,
        &evaluation(
            EvalTarget {
                object_ref: &object_ref,
                action: ACTION_RETAIN,
            },
            &refs,
        ),
    )
    .expect("evaluate");
    assert_eq!(outcome.receipt.decision, "pass");
    assert_eq!(outcome.tombstone, None);
}

#[test]
fn evaluation_diagnostics_follow_the_receipt_order() {
    let object_ref = token("held-object");
    let retained = vec![token("dependency")];
    let index_value = reference_index_value(&ReferenceIndexInput {
        object_ref: object_ref.clone(),
        object_kind: KIND.to_string(),
        pin_refs: Vec::new(),
        retained_refs: Vec::new(),
        tombstone_refs: Vec::new(),
        remote_refs: Vec::new(),
        is_complete: false,
    })
    .expect("index value");
    let index = parse_reference_index(&index_value).expect("index");
    let denied = EvaluationInput {
        retention_class: CLASS_LEGAL_HOLD,
        is_reference_index_complete: false,
        retained_refs: &retained,
        remote_refs: &retained,
        has_delete_authority: false,
        has_remote_gc_clearance: false,
        ..evaluation(
            EvalTarget {
                object_ref: &object_ref,
                action: ACTION_DELETE,
            },
            &[],
        )
    };
    assert_eq!(evaluation_diagnostics(&denied, &index).expect("diagnostics"), [
        "incomplete-reference-proof",
        "retained-dependencies-present",
        "retention-policy-missing",
        "retention-evidence-missing",
        "delete-authority-missing",
        "remote-cache-refs-present",
        "legal-hold-class-not-deletable",
    ]);
    let compaction = evaluation(
        EvalTarget {
            object_ref: &object_ref,
            action: ACTION_COMPACT,
        },
        &retained,
    );
    assert_eq!(evaluation_diagnostics(&compaction, &index).expect("diagnostics"), [
        "private-secret-ref-compaction-denied"
    ]);
}

#[test]
fn evaluate_denies_an_unknown_action_before_reading() {
    let store = MemoryStore::default();
    let object_ref = token("object");
    let shred = evaluate(
        &store,
        &evaluation(
            EvalTarget {
                object_ref: &object_ref,
                action: "shred",
            },
            &[],
        ),
    );
    assert_eq!(shred, Err(PortError::Kernel(KernelError::invalid_harness("unsupported retention action shred"))));
}

#[test]
fn read_tombstone_denies_a_misfiled_tombstone() {
    let object_ref = token("misfiled-object");
    let refs = vec![token("policy")];
    let outcome = evaluate(
        &MemoryStore::default(),
        &evaluation(
            EvalTarget {
                object_ref: &object_ref,
                action: ACTION_DELETE,
            },
            &refs,
        ),
    )
    .expect("evaluate");
    let tombstone = outcome.tombstone.expect("tombstone");
    let mut store = MemoryStore::default();
    let elsewhere = token("elsewhere");
    store.insert_as(Directory::Tombstones, &elsewhere, &tombstone.value);
    let mismatch = KernelError::invalid_harness("stored retention tombstone ref mismatch");
    assert_eq!(read_tombstone(&store, &elsewhere), Err(PortError::Kernel(mismatch)));
}
