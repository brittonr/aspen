//! A ledger failure at the anchor, checkpoint and freshness reads reaches the shell's caller as the
//! ledger raised it: the same `Failure` variant and text, not rewrapped as invalid chain evidence.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::*;

fn chain() -> ChainScope {
    ChainScope::new("evidence-ledger", "node-a", "epoch-1")
}

fn append_genesis(root: &Path) -> ChainLink {
    let value = chain_link_value(&ChainLinkInput::genesis(
        chain(),
        stored_payload(root, "payload-a"),
        Vec::new(),
        sample_producer(),
        ref_for("genesis-input"),
    ));
    append_chain_link(root, &value).expect("append genesis");
    parse_chain_link(&value).expect("parse genesis")
}

/// The failure the ledger itself raises reading the absent `artifact_ref`.
fn ledger_failure(root: &Path, artifact_ref: &str) -> Failure {
    crate::journal::read_artifact(root, artifact_ref).expect_err("artifact is absent")
}

#[test]
fn anchor_link_read_failure_reaches_the_shell_unchanged() {
    let root = temp_dir("chain-anchor-store-failure");
    append_genesis(&root);
    let absent_link = ref_for("absent-link");
    let failure = publish_chain_anchor(&root, &chain(), &absent_link, &[], &sample_producer())
        .expect_err("anchor link read fails");
    assert_eq!(failure, ledger_failure(&root, &absent_link));
}

#[test]
fn checkpoint_verify_receipt_read_failure_reaches_the_shell_unchanged() {
    let root = temp_dir("chain-checkpoint-store-failure");
    let genesis = append_genesis(&root);
    let absent_receipt = ref_for("absent-verify-receipt");
    let failure = accept_chain_checkpoint(&root, &ChainCheckpointInput {
        chain: chain(),
        prior_checkpoint_ref: None,
        anchor_link_ref: genesis.link_ref.clone(),
        head_ref: genesis.link_ref,
        verify_receipt_ref: absent_receipt.clone(),
        range_predicate_ref: ref_for("absent-range-predicate"),
        policy_refs: Vec::new(),
        membership_refs: Vec::new(),
        producer: sample_producer(),
        checks: checkpoint_checks(),
    })
    .expect_err("verify receipt read fails");
    assert_eq!(failure, ledger_failure(&root, &absent_receipt));
}

#[test]
fn checkpoint_freshness_read_failure_reaches_the_shell_unchanged() {
    let root = temp_dir("chain-freshness-store-failure");
    let genesis = append_genesis(&root);
    let absent_checkpoint = ref_for("absent-checkpoint");
    let failure = validate_chain_checkpoint_freshness(&root, &chain(), &absent_checkpoint, Some(&genesis.link_ref))
        .expect_err("checkpoint read fails");
    assert_eq!(failure, ledger_failure(&root, &absent_checkpoint));
}
