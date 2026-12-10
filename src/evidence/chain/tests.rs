//! Chain shell tests over a ledger under a temporary node-state root.

type TestCase = hegel::TestCase;

use super::*;

type Value<T> = preserves::Value<T>;

fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::preserves_rail::canonical_hash(value)
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

fn string(value: &str) -> IoValue {
    crate::preserves_rail::string(value)
}

fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::preserves_rail::value_to_iovalue(value)
}

fn record_ref_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} ...> ref sequence")))?;
    let sequence = record[0]
        .collect_sequence()
        .ok_or_else(|| Failure::invalid_harness(format!("expected sequence for {label}")))?;
    sequence
        .iter()
        .map(|value| {
            value
                .as_string()
                .map(|value| value.into_owned())
                .ok_or_else(|| Failure::invalid_harness(format!("expected string for {label}")))
        })
        .collect()
}

fn chain_record(chain: &ChainScope) -> IoValue {
    record("chain", vec![
        record("scope", vec![string(&chain.scope)]),
        record("id", vec![string(&chain.id)]),
        record("epoch", vec![string(&chain.epoch)]),
    ])
}

fn scope_context_refs(chain: &ChainScope) -> Result<Vec<String>> {
    Ok(vec![canonical_hash(&chain_record(chain))?])
}

/// The kernel's chain link and predicate receipt are byte-identical to the values the shell built
/// with the rail's `IOValue` builders before the extraction.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]
#[test]
fn chain_value_bytes_match_the_rail_encoding() {
    let sequence = crate::preserves_rail::sequence;
    let reference = |label: &str| canonical_hash(&string(label)).expect("ref");
    let chain = ChainScope::new("release", "aspen", "2026");
    let input = ChainLinkInput::genesis(
        chain.clone(),
        ChainPayload::new("receipt", reference("payload"), "schema"),
        vec![ChainContextRef::new("policy", reference("policy"))],
        ChainProducer::new("producer", reference("key")),
        reference("trellis"),
    );
    let check = |check: &ChainCheck| record("check", vec![string(&check.name), string(&check.decision)]);
    let expected = record("chain-link-v1", vec![
        string(crate::preserves_rail::EVIDENCE_CHAIN_LINK_SCHEMA),
        chain_record(&chain),
        record("seq", vec![crate::preserves_rail::u64_value(0)]),
        record("prev", vec![record("none", Vec::new())]),
        record("payload", vec![
            record("kind", vec![string("receipt")]),
            record("ref", vec![string(&reference("payload"))]),
            record("schema", vec![string("schema")]),
        ]),
        record("context", vec![sequence(vec![record("ref", vec![
            string("policy"),
            string(&reference("policy")),
        ])])]),
        record("producer", vec![
            record("id", vec![string("producer")]),
            record("key", vec![string(&reference("key"))]),
        ]),
        record("trellis", vec![
            record("predicate", vec![string(GENESIS_VALID_PREDICATE)]),
            record("input", vec![string(&reference("trellis"))]),
            record("decision", vec![string("pass")]),
        ]),
        record("checks", vec![sequence(input.checks.iter().map(check).collect())]),
    ]);
    let kernel = chain_link_value(&input);
    assert_eq!(chain_link_ref(&kernel).expect("kernel ref"), canonical_hash(&expected).expect("rail ref"));

    let subjects = vec![reference("subject")];
    let receipt = chain_predicate_receipt_value(&ChainPredicateReceiptValueInput {
        predicate: SEGMENT_NO_GAP_PREDICATE,
        decision: "pass",
        subject_refs: &subjects,
        input_refs: &[],
        context_refs: &subjects,
        checks: &[ChainCheck::pass("segment-contiguity")],
    });
    let refs = |values: &[String]| sequence(values.iter().map(|value| string(value)).collect());
    let expected_receipt = record("chain-predicate-receipt-v1", vec![
        string(crate::preserves_rail::EVIDENCE_CHAIN_PREDICATE_RECEIPT_SCHEMA),
        record("predicate", vec![string(SEGMENT_NO_GAP_PREDICATE)]),
        record("decision", vec![string("pass")]),
        record("subjects", vec![refs(&subjects)]),
        record("inputs", vec![refs(&[])]),
        record("context", vec![refs(&subjects)]),
        record("checks", vec![sequence(vec![check(&ChainCheck::pass("segment-contiguity"))])]),
    ]);
    assert_eq!(
        crate::preserves_rail::canonical_bytes(&receipt).expect("kernel bytes"),
        crate::preserves_rail::canonical_bytes(&expected_receipt).expect("rail bytes")
    );
}

/// The shell encoders' values for the tests, which fail when the rail bridge refuses one.
fn chain_link_value(input: &ChainLinkInput) -> IoValue {
    super::chain_link_value(input).expect("chain link value")
}

fn chain_predicate_receipt_value(input: &ChainPredicateReceiptValueInput<'_>) -> IoValue {
    super::chain_predicate_receipt_value(input).expect("chain predicate receipt value")
}

fn chain_verify_receipt_value_with_policy(input: &ChainVerifyReceiptPolicyValueInput<'_>) -> IoValue {
    super::chain_verify_receipt_value_with_policy(input).expect("chain verify receipt value")
}

#[path = "tests/ledger/checkpoints.rs"]
mod checkpoints;
#[path = "tests/ledger/delete.rs"]
mod delete;
#[path = "tests/ledger/diagnostics.rs"]
mod diagnostics;
#[path = "tests/ledger/fixtures.rs"]
mod fixtures;
#[path = "tests/ledger/gc.rs"]
mod gc;
#[path = "tests/ledger/links.rs"]
mod links;
#[path = "../parts/chain/tests/m000/p003/body.rs"]
mod support;

use self::checkpoints::*;
use self::delete::*;
use self::diagnostics::*;
use self::fixtures::*;
use self::support::*;

#[path = "tests/parity.rs"]
mod parity;
#[path = "tests/storage.rs"]
mod storage;
#[path = "tests/verdicts.rs"]
mod verdicts;
