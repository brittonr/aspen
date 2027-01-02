//! Canonical chain link, anchor, checkpoint, receipt and fork-evidence values.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub fn chain_link_value(input: &ChainLinkInput) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("chain-link-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::EVIDENCE_CHAIN_LINK_SCHEMA),
        chain_record(&input.chain),
        molten_preserves_core::build::record("seq", vec![molten_preserves_core::build::u64_value(input.sequence)]),
        molten_preserves_core::build::record("prev", vec![molten_preserves_core::build::optional_ref_value(
            input.previous_link_ref.as_deref(),
        )]),
        molten_preserves_core::build::record("payload", vec![
            molten_preserves_core::build::record("kind", vec![molten_preserves_core::build::string(
                &input.payload.kind,
            )]),
            molten_preserves_core::build::record("ref", vec![molten_preserves_core::build::string(
                &input.payload.artifact_ref,
            )]),
            molten_preserves_core::build::record("schema", vec![molten_preserves_core::build::string(
                &input.payload.schema,
            )]),
        ]),
        molten_preserves_core::build::record("context", vec![molten_preserves_core::build::sequence(
            input
                .context_refs
                .iter()
                .map(|context| {
                    molten_preserves_core::build::record("ref", vec![
                        molten_preserves_core::build::string(&context.label),
                        molten_preserves_core::build::string(&context.artifact_ref),
                    ])
                })
                .collect(),
        )]),
        producer_record(&input.producer),
        molten_preserves_core::build::record("trellis", vec![
            molten_preserves_core::build::record("predicate", vec![molten_preserves_core::build::string(
                &input.trellis.predicate,
            )]),
            molten_preserves_core::build::record("input", vec![molten_preserves_core::build::string(
                &input.trellis.input_ref,
            )]),
            molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(
                &input.trellis.decision,
            )]),
        ]),
        checks_record(&input.checks),
    ])
}

/// The ref of a chain link: the `blake3:` ref of its canonical value.
pub fn chain_link_ref(value: &molten_preserves_core::model::PackedValue) -> String {
    molten_preserves_core::build::canonical_hash(value)
}

pub fn chain_append_receipt_value(
    link: &ChainLink,
    head_before: Option<&str>,
    predicate_receipt_ref: &str,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("chain-append-receipt-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::EVIDENCE_CHAIN_APPEND_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string("pass")]),
        chain_record(&link.chain),
        molten_preserves_core::build::record("link", vec![molten_preserves_core::build::string(&link.link_ref)]),
        molten_preserves_core::build::record("payload", vec![molten_preserves_core::build::string(
            &link.payload.artifact_ref,
        )]),
        molten_preserves_core::build::record("head-before", vec![molten_preserves_core::build::optional_ref_value(
            head_before,
        )]),
        molten_preserves_core::build::record("head-after", vec![molten_preserves_core::build::string(&link.link_ref)]),
        molten_preserves_core::build::record("predicates", vec![molten_preserves_core::build::refs_sequence(&[
            predicate_receipt_ref,
        ])]),
        checks_record(&[
            ChainCheck::pass("canonical-link-ref"),
            ChainCheck::pass("payload-ref-available"),
            ChainCheck::pass("immutable-ledger-artifact"),
            ChainCheck::pass("head-advance"),
            ChainCheck::pass("no-unexpected-fork"),
            ChainCheck::pass(if head_before.is_some() {
                "append-valid"
            } else {
                "genesis-valid"
            }),
        ]),
    ])
}

pub fn chain_anchor_value(
    chain: &ChainScope,
    link_ref: &str,
    policy_refs: &[String],
    producer: &ChainProducer,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("chain-anchor-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::EVIDENCE_CHAIN_ANCHOR_SCHEMA),
        chain_record(chain),
        molten_preserves_core::build::record("anchor", vec![molten_preserves_core::build::string(link_ref)]),
        molten_preserves_core::build::record("policy", vec![molten_preserves_core::build::refs_sequence(policy_refs)]),
        producer_record(producer),
        checks_record(&[
            ChainCheck::pass("trusted-anchor"),
            ChainCheck::pass("anchor-link-available"),
        ]),
    ])
}

pub fn chain_checkpoint_value(input: &ChainCheckpointInput) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("chain-checkpoint-v2", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::EVIDENCE_CHAIN_CHECKPOINT_SCHEMA),
        chain_record(&input.chain),
        molten_preserves_core::build::record("prior-checkpoint", vec![
            molten_preserves_core::build::optional_ref_value(input.prior_checkpoint_ref.as_deref()),
        ]),
        molten_preserves_core::build::record("range", vec![
            molten_preserves_core::build::record("anchor", vec![molten_preserves_core::build::string(
                &input.anchor_link_ref,
            )]),
            molten_preserves_core::build::record("head", vec![molten_preserves_core::build::string(&input.head_ref)]),
            molten_preserves_core::build::record("verify-receipt", vec![molten_preserves_core::build::string(
                &input.verify_receipt_ref,
            )]),
            molten_preserves_core::build::record("predicate", vec![molten_preserves_core::build::string(
                &input.range_predicate_ref,
            )]),
        ]),
        molten_preserves_core::build::record("policy", vec![molten_preserves_core::build::refs_sequence(
            &input.policy_refs,
        )]),
        molten_preserves_core::build::record("membership", vec![molten_preserves_core::build::refs_sequence(
            &input.membership_refs,
        )]),
        molten_preserves_core::build::record("control-plane", vec![
            molten_preserves_core::build::record("mode", vec![molten_preserves_core::build::string(
                CHECKPOINT_CONTROL_PLANE_MODE,
            )]),
            molten_preserves_core::build::record("command", vec![molten_preserves_core::build::string(
                "accept-chain-head",
            )]),
        ]),
        producer_record(&input.producer),
        checks_record(&input.checks),
    ])
}

pub fn chain_verify_receipt_value(
    input: &ChainVerifyReceiptValueInput<'_>,
) -> molten_preserves_core::model::PackedValue {
    chain_verify_receipt_value_with_policy(&ChainVerifyReceiptPolicyValueInput {
        receipt: *input,
        predicate_receipt_refs: &[],
        fork_policy: ChainForkPolicy::RejectUnexpectedForks,
    })
}

pub fn chain_verify_receipt_value_with_policy(
    input: &ChainVerifyReceiptPolicyValueInput<'_>,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("chain-verify-receipt-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(
            input.receipt.decision,
        )]),
        chain_record(input.receipt.chain),
        molten_preserves_core::build::record("anchor", vec![molten_preserves_core::build::optional_ref_value(
            input.receipt.anchor_ref,
        )]),
        molten_preserves_core::build::record("expected-head", vec![molten_preserves_core::build::optional_ref_value(
            input.receipt.expected_head,
        )]),
        molten_preserves_core::build::record("discovered-heads", vec![molten_preserves_core::build::refs_sequence(
            input.receipt.discovered_heads,
        )]),
        molten_preserves_core::build::record("verified-links", vec![molten_preserves_core::build::refs_sequence(
            input.receipt.verified_links,
        )]),
        molten_preserves_core::build::record("payloads", vec![molten_preserves_core::build::refs_sequence(
            input.receipt.payload_refs,
        )]),
        molten_preserves_core::build::record("predicates", vec![molten_preserves_core::build::refs_sequence(
            input.predicate_receipt_refs,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::sequence(
            input.receipt.diagnostics.iter().map(diagnostic_value).collect(),
        )]),
        checks_record(&[
            ChainCheck::new(
                "no-gap-segment",
                inspection::diagnose::check_decision(input.receipt.diagnostics, inspection::diagnose::GAP_KINDS),
            ),
            ChainCheck::new(
                "no-fork-policy",
                inspection::diagnose::fork_decision(input.receipt.diagnostics, input.fork_policy),
            ),
            ChainCheck::new(
                "payload-availability",
                inspection::diagnose::check_decision(input.receipt.diagnostics, &["missing-payload"]),
            ),
            ChainCheck::new(
                "anchor-descent",
                inspection::diagnose::check_decision(input.receipt.diagnostics, inspection::diagnose::ANCHOR_KINDS),
            ),
            ChainCheck::new(
                "expected-head",
                inspection::diagnose::check_decision(input.receipt.diagnostics, inspection::diagnose::HEAD_KINDS),
            ),
        ]),
    ])
}

pub fn chain_predicate_receipt_value(
    input: &ChainPredicateReceiptValueInput<'_>,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("chain-predicate-receipt-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::EVIDENCE_CHAIN_PREDICATE_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("predicate", vec![molten_preserves_core::build::string(input.predicate)]),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(input.decision)]),
        molten_preserves_core::build::record("subjects", vec![molten_preserves_core::build::refs_sequence(
            input.subject_refs,
        )]),
        molten_preserves_core::build::record("inputs", vec![molten_preserves_core::build::refs_sequence(
            input.input_refs,
        )]),
        molten_preserves_core::build::record("context", vec![molten_preserves_core::build::refs_sequence(
            input.context_refs,
        )]),
        checks_record(input.checks),
    ])
}

pub fn chain_fork_record_value(input: &ChainForkRecordValueInput<'_>) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("chain-fork-evidence-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::EVIDENCE_CHAIN_FORK_EVIDENCE_SCHEMA),
        chain_record(input.chain),
        molten_preserves_core::build::record("parent", vec![molten_preserves_core::build::optional_ref_value(
            input.parent_ref,
        )]),
        molten_preserves_core::build::record("children", vec![molten_preserves_core::build::refs_sequence(
            input.child_refs,
        )]),
        molten_preserves_core::build::record("selected-head", vec![molten_preserves_core::build::optional_ref_value(
            input.selected_head,
        )]),
        molten_preserves_core::build::record("profile", vec![molten_preserves_core::build::string(
            input.fork_policy.profile(),
        )]),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(
            input.fork_policy.decision_for_fork(),
        )]),
        checks_record(&[
            ChainCheck::pass("fork-detected"),
            ChainCheck::pass("fork-policy-profile"),
            ChainCheck::pass("diagnostic-retention"),
        ]),
    ])
}

/// `<chain <scope ..> <id ..> <epoch ..>>`.
pub(crate) fn chain_record(chain: &ChainScope) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("chain", vec![
        molten_preserves_core::build::record("scope", vec![molten_preserves_core::build::string(&chain.scope)]),
        molten_preserves_core::build::record("id", vec![molten_preserves_core::build::string(&chain.id)]),
        molten_preserves_core::build::record("epoch", vec![molten_preserves_core::build::string(&chain.epoch)]),
    ])
}

fn producer_record(producer: &ChainProducer) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("producer", vec![
        molten_preserves_core::build::record("id", vec![molten_preserves_core::build::string(&producer.id)]),
        molten_preserves_core::build::record("key", vec![molten_preserves_core::build::string(&producer.key_ref)]),
    ])
}

fn checks_record(checks: &[ChainCheck]) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("checks", vec![molten_preserves_core::build::sequence(
        checks.iter().map(check_value).collect(),
    )])
}

fn check_value(check: &ChainCheck) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("check", vec![
        molten_preserves_core::build::string(&check.name),
        molten_preserves_core::build::string(&check.decision),
    ])
}

fn diagnostic_value(diagnostic: &ChainDiagnostic) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("diagnostic", vec![
        molten_preserves_core::build::string(&diagnostic.kind),
        molten_preserves_core::build::string(&diagnostic.detail),
        molten_preserves_core::build::refs_sequence(&diagnostic.refs),
    ])
}
