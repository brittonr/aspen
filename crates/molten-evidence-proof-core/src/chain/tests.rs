// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use molten_preserves_core::identity::ContentRef;

use super::append::prior_head;
use super::checkpoint::validate_checkpoint_against_index;
use super::diagnose::select_head_for_verification;
use super::diagnose::validate_verified_segment;
use super::*;
use crate::error::EvidenceError;

fn reference(label: &str) -> String {
    ContentRef::of_bytes(label.as_bytes()).into_string()
}

fn scope() -> ChainScope {
    ChainScope::new("release", "aspen", "2026")
}

fn genesis(label: &str) -> ChainLink {
    let input = ChainLinkInput::genesis(
        scope(),
        ChainPayload::new("receipt", reference(&format!("payload:{label}")), "schema"),
        vec![ChainContextRef::new("policy", reference("policy"))],
        ChainProducer::new("producer", reference("key")),
        reference("trellis-input"),
    );
    link(input, label)
}

fn successor(previous: &ChainLink, label: &str) -> ChainLink {
    let input = ChainLinkInput::append(
        previous,
        ChainPayload::new("receipt", reference(&format!("payload:{label}")), "schema"),
        Vec::new(),
        ChainProducer::new("producer", reference("key")),
        reference("trellis-input"),
    );
    link(input, label)
}

fn link(input: ChainLinkInput, label: &str) -> ChainLink {
    ChainLink {
        link_ref: reference(&format!("link:{label}")),
        chain: input.chain,
        sequence: input.sequence,
        previous_link_ref: input.previous_link_ref,
        payload: input.payload,
        context_refs: input.context_refs,
        producer: input.producer,
        trellis: input.trellis,
        checks: input.checks,
    }
}

fn indexed(links: &[&ChainLink]) -> ChainIndex {
    let mut index = ChainIndex::default();
    for link in links {
        index.insert_link(&link.link_ref, (*link).clone()).expect("index link");
    }
    index.finish_heads().expect("finish heads");
    index
}

fn message(result: Result<impl core::fmt::Debug, EvidenceError>) -> String {
    match result {
        Err(EvidenceError::Invalid(message)) => message,
        other => panic!("expected an invalid-artifact refusal, got {other:?}"),
    }
}

#[test]
fn genesis_and_append_validate_and_reject_tampering() {
    let first = genesis("a");
    let second = successor(&first, "b");
    assert!(validate_genesis(&first).is_ok());
    assert!(validate_append(&first, &second).is_ok());

    let mut skipped = second.clone();
    skipped.sequence = 5;
    assert_eq!(
        message(validate_append(&first, &skipped)),
        "append sequence must be previous + 1: got 5, expected 1"
    );
    let mut unbound = first.clone();
    unbound.producer.key_ref = "sha256:key".to_owned();
    assert_eq!(
        message(validate_genesis(&unbound)),
        "unsupported producer key ref sha256:key; expected canonical content ref: invalid harness artifact: content ref must start with blake3:, got sha256:key"
    );
    let mut unchecked = first;
    unchecked.checks.retain(|check| check.name != "no-previous-link");
    assert_eq!(message(validate_genesis(&unchecked)), "chain link missing pass check no-previous-link");
}

#[test]
fn index_derives_heads_and_rejects_ref_mismatch() {
    let first = genesis("a");
    let second = successor(&first, "b");
    let index = indexed(&[&first, &second]);
    assert_eq!(index.heads_for_chain(&scope()), vec![second.link_ref.clone()]);
    assert_eq!(index.children_for_parent(&first.link_ref), vec![second.link_ref.clone()]);

    let mut mismatched = ChainIndex::default();
    let refusal = message(mismatched.insert_link(&reference("elsewhere"), first));
    assert!(refusal.starts_with("ledger chain-link ref mismatch: index entry blake3:"));
}

#[test]
fn append_admission_follows_the_single_head() {
    let first = genesis("a");
    let second = successor(&first, "b");
    let index = indexed(&[&first]);
    assert_eq!(prior_head(&index, &second).expect("advance head"), Some(first.link_ref.clone()));
    assert!(message(prior_head(&index, &genesis("other"))).starts_with("genesis append has stale chain head"));

    let forked = indexed(&[&first, &second]);
    let rival = successor(&first, "c");
    assert!(message(prior_head(&forked, &rival)).starts_with("unexpected fork for parent "));
}

#[test]
fn verification_selects_heads_and_flags_gaps() {
    let first = genesis("a");
    let second = successor(&first, "b");
    let index = indexed(&[&first, &second]);
    let heads = index.heads_for_chain(&scope());
    let mut diagnostics = Vec::new();
    let selected = select_head_for_verification(Some(&first.link_ref), &heads, &index, &scope(), &mut diagnostics);
    assert_eq!(selected.as_deref(), Some(first.link_ref.as_str()));
    assert_eq!(diagnostics[0].kind, "stale-head");

    let mut clean = Vec::new();
    validate_verified_segment(&index, None, &[first.link_ref.clone(), second.link_ref.clone()], &mut clean);
    assert!(clean.is_empty());
    let mut gap = Vec::new();
    validate_verified_segment(&index, None, &[first.link_ref.clone(), reference("missing")], &mut gap);
    assert_eq!(gap[0].kind, "gap");
    assert_eq!(diagnose::predicate_decision(&gap, ChainForkPolicy::RetainForkEvidence, diagnose::GAP_KINDS), "fail");
    let fork = vec![ChainDiagnostic::new("fork", "two heads", Vec::new())];
    assert_eq!(diagnose::segment_decision(&fork, ChainForkPolicy::RetainForkEvidence), "pass");
    assert_eq!(diagnose::fork_decision(&fork, ChainForkPolicy::RetainForkEvidence), "retained");
    assert_eq!(diagnose::segment_decision(&fork, ChainForkPolicy::RejectUnexpectedForks), "fail");
}

#[test]
fn checkpoint_admission_requires_current_head_and_prior_succession() {
    let first = genesis("a");
    let second = successor(&first, "b");
    let index = indexed(&[&first, &second]);
    let mut input = ChainCheckpointInput {
        chain: scope(),
        prior_checkpoint_ref: None,
        anchor_link_ref: first.link_ref.clone(),
        head_ref: second.link_ref.clone(),
        verify_receipt_ref: reference("verify"),
        range_predicate_ref: reference("range"),
        policy_refs: Vec::new(),
        membership_refs: Vec::new(),
        producer: ChainProducer::new("producer", reference("key")),
        checks: Vec::new(),
    };
    assert!(validate_checkpoint_against_index(&index, &input).is_ok());

    input.head_ref = first.link_ref.clone();
    assert!(message(validate_checkpoint_against_index(&index, &input)).starts_with("checkpoint head "));
    input.prior_checkpoint_ref = Some(reference("prior"));
    assert_eq!(
        message(validate_checkpoint_against_index(&index, &input)),
        format!("prior checkpoint {} is unavailable in ledger", reference("prior"))
    );
}
