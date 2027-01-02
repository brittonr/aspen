//! Byte parity of the kernel's chain append receipts, anchors and checkpoints with the values the
//! shell built with the rail's `IOValue` builders before the extraction. Each `rail_*` builder
//! transcribes the shell encoder at `bf7851dcd`; `verdicts` covers verify receipts and forks.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::*;

pub(super) fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::codec::sequence(values)
}

pub(super) fn refs(values: &[String]) -> IoValue {
    sequence(values.iter().map(|value| string(value)).collect())
}

pub(super) fn optional_ref(value: Option<&str>) -> IoValue {
    value.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![string(value)]))
}

pub(super) fn pass(name: &str) -> IoValue {
    record("check", vec![string(name), string("pass")])
}

fn check_value(check: &ChainCheck) -> IoValue {
    record("check", vec![string(&check.name), string(&check.decision)])
}

fn producer_record(producer: &ChainProducer) -> IoValue {
    record("producer", vec![
        record("id", vec![string(&producer.id)]),
        record("key", vec![string(&producer.key_ref)]),
    ])
}

pub(super) fn reference(label: &str) -> String {
    canonical_hash(&string(label)).expect("ref")
}

pub(super) fn assert_same_bytes(kernel: &IoValue, rail: &IoValue) {
    assert_eq!(
        crate::codec::canonical_bytes(kernel).expect("kernel bytes"),
        crate::codec::canonical_bytes(rail).expect("rail bytes")
    );
}

pub(super) fn scope() -> ChainScope {
    ChainScope::new("release", "aspen", "2026")
}

fn producer() -> ChainProducer {
    ChainProducer::new("producer", reference("key"))
}

fn genesis_link() -> ChainLink {
    let input = ChainLinkInput::genesis(
        scope(),
        ChainPayload::new("receipt", reference("payload"), "schema"),
        Vec::new(),
        producer(),
        reference("trellis"),
    );
    parse_chain_link(&chain_link_value(&input)).expect("parse link")
}

fn rail_append_receipt(link: &ChainLink, head_before: Option<&str>, predicate_receipt_ref: &str) -> IoValue {
    let mut checks = vec![
        pass("canonical-link-ref"),
        pass("payload-ref-available"),
        pass("immutable-ledger-artifact"),
        pass("head-advance"),
        pass("no-unexpected-fork"),
    ];
    if head_before.is_some() {
        checks.push(pass("append-valid"));
    } else {
        checks.push(pass("genesis-valid"));
    }
    debug_assert_eq!(checks.len(), 6);
    debug_assert!(!predicate_receipt_ref.is_empty());
    record("chain-append-receipt-v1", vec![
        string(crate::codec::EVIDENCE_CHAIN_APPEND_RECEIPT_SCHEMA),
        record("decision", vec![string("pass")]),
        chain_record(&link.chain),
        record("link", vec![string(&link.link_ref)]),
        record("payload", vec![string(&link.payload.artifact_ref)]),
        record("head-before", vec![optional_ref(head_before)]),
        record("head-after", vec![string(&link.link_ref)]),
        record("predicates", vec![refs(&[predicate_receipt_ref.to_string()])]),
        record("checks", vec![sequence(checks)]),
    ])
}

#[test]
fn chain_append_receipt_bytes_match_the_rail_encoding() {
    let link = genesis_link();
    let predicate = reference("predicate");
    let head = reference("head");
    for head_before in [None, Some(head.as_str())] {
        let kernel = super::super::chain_append_receipt_value(&link, head_before, &predicate).expect("receipt");
        assert_same_bytes(&kernel, &rail_append_receipt(&link, head_before, &predicate));
    }
}

#[test]
fn chain_anchor_bytes_match_the_rail_encoding() {
    let link = genesis_link();
    let policies = vec![reference("policy-a"), reference("policy-b")];
    let kernel = super::super::chain_anchor_value(&scope(), &link.link_ref, &policies, &producer()).expect("anchor");
    let rail = record("chain-anchor-v1", vec![
        string(crate::codec::EVIDENCE_CHAIN_ANCHOR_SCHEMA),
        chain_record(&scope()),
        record("anchor", vec![string(&link.link_ref)]),
        record("policy", vec![refs(&policies)]),
        producer_record(&producer()),
        record("checks", vec![sequence(vec![pass("trusted-anchor"), pass("anchor-link-available")])]),
    ]);
    assert_same_bytes(&kernel, &rail);
    let anchor = parse_chain_anchor(&kernel).expect("parse anchor");
    assert_eq!(anchor.anchor_ref, canonical_hash(&rail).expect("rail ref"));
}

fn rail_checkpoint(input: &ChainCheckpointInput) -> IoValue {
    record("chain-checkpoint-v2", vec![
        string(crate::codec::EVIDENCE_CHAIN_CHECKPOINT_SCHEMA),
        chain_record(&input.chain),
        record("prior-checkpoint", vec![optional_ref(input.prior_checkpoint_ref.as_deref())]),
        record("range", vec![
            record("anchor", vec![string(&input.anchor_link_ref)]),
            record("head", vec![string(&input.head_ref)]),
            record("verify-receipt", vec![string(&input.verify_receipt_ref)]),
            record("predicate", vec![string(&input.range_predicate_ref)]),
        ]),
        record("policy", vec![refs(&input.policy_refs)]),
        record("membership", vec![refs(&input.membership_refs)]),
        record("control-plane", vec![
            record("mode", vec![string(CHECKPOINT_CONTROL_PLANE_MODE)]),
            record("command", vec![string("accept-chain-head")]),
        ]),
        producer_record(&input.producer),
        record("checks", vec![sequence(input.checks.iter().map(check_value).collect())]),
    ])
}

#[test]
fn chain_checkpoint_bytes_match_the_rail_encoding() {
    for prior_checkpoint_ref in [None, Some(reference("prior"))] {
        let input = ChainCheckpointInput {
            chain: scope(),
            prior_checkpoint_ref,
            anchor_link_ref: reference("anchor"),
            head_ref: reference("head"),
            verify_receipt_ref: reference("verify"),
            range_predicate_ref: reference("range"),
            policy_refs: vec![reference("policy")],
            membership_refs: vec![reference("member-a"), reference("member-b")],
            producer: producer(),
            checks: vec![
                ChainCheck::pass("verified-range"),
                ChainCheck::new("checkpoint-freshness", "fail"),
            ],
        };
        let kernel = super::super::chain_checkpoint_value(&input).expect("checkpoint");
        assert_same_bytes(&kernel, &rail_checkpoint(&input));
    }
}
