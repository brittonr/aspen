//! Predicate receipts and fork evidence a chain operation stores beside the links it judges.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The facts of a verified segment its predicate receipts judge.
pub(crate) struct SegmentPredicates<'a> {
    pub(crate) decision: &'a str,
    pub(crate) chain: &'a ChainScope,
    pub(crate) anchor_ref: Option<&'a str>,
    pub(crate) expected_head: Option<&'a str>,
    pub(crate) discovered_heads: &'a [String],
    pub(crate) verified_links: &'a [String],
    pub(crate) payload_refs: &'a [String],
    pub(crate) diagnostics: &'a [ChainDiagnostic],
    pub(crate) fork_policy: ChainForkPolicy,
}

/// Stores fork evidence for `input` and returns its ref.
pub(crate) fn store_chain_fork_record<S: ChainArtifactStore>(
    store: &mut S,
    input: &ChainForkRecordValueInput<'_>,
) -> ChainResult<String, S> {
    let value = chain_fork_record_value(input);
    let parsed = parse_chain_fork_record(&value)?;
    import_expecting(store, &value, ExpectedImport {
        expected_ref: &parsed.evidence_ref,
        what: "fork evidence",
    })?;
    Ok(parsed.evidence_ref)
}

/// Stores a predicate receipt for `input` and returns its ref.
pub(super) fn store_chain_predicate_receipt<S: ChainArtifactStore>(
    store: &mut S,
    input: &ChainPredicateReceiptValueInput<'_>,
) -> ChainResult<String, S> {
    let value = chain_predicate_receipt_value(input);
    let parsed = parse_chain_predicate_receipt(&value)?;
    import_expecting(store, &value, ExpectedImport {
        expected_ref: &parsed.receipt_ref,
        what: "chain predicate receipt",
    })?;
    Ok(parsed.receipt_ref)
}

/// The genesis- or append-valid predicate receipt of an admitted link.
pub(super) fn append_predicate_ref<S: ChainArtifactStore>(
    store: &mut S,
    link: &ChainLink,
    head_before: Option<&str>,
) -> ChainResult<String, S> {
    let predicate = if head_before.is_some() {
        APPEND_VALID_PREDICATE
    } else {
        GENESIS_VALID_PREDICATE
    };
    let checks = [
        ChainCheck::pass("trellis-bounded-predicate"),
        ChainCheck::pass("predicate-decision-binding"),
    ];
    store_chain_predicate_receipt(store, &ChainPredicateReceiptValueInput {
        predicate,
        decision: "pass",
        subject_refs: core::slice::from_ref(&link.link_ref),
        input_refs: &append::predicate_input_refs(link),
        context_refs: &append::predicate_context_refs(link),
        checks: &checks,
    })
}

/// The segment's no-gap, no-fork, descent and (for a passing anchored range) checkpoint-coverage
/// predicate receipts, in that order.
pub(crate) fn store_segment_predicate_receipts<S: ChainArtifactStore>(
    store: &mut S,
    input: &SegmentPredicates<'_>,
) -> ChainResult<Vec<String>, S> {
    let scope_refs = scope_context_refs(input.chain);
    let gap_checks = [
        ChainCheck::pass("segment-contiguity"),
        ChainCheck::pass("canonical-link-order"),
    ];
    let mut refs = Vec::with_capacity(4);
    refs.push(store_chain_predicate_receipt(store, &ChainPredicateReceiptValueInput {
        predicate: SEGMENT_NO_GAP_PREDICATE,
        decision: inspection::diagnose::predicate_decision(
            input.diagnostics,
            input.fork_policy,
            inspection::diagnose::GAP_KINDS,
        ),
        subject_refs: input.verified_links,
        input_refs: input.payload_refs,
        context_refs: &scope_refs,
        checks: &gap_checks,
    })?);
    let fork_checks = [
        ChainCheck::pass("fork-policy-profile"),
        ChainCheck::pass("fork-evidence-binding"),
    ];
    refs.push(store_chain_predicate_receipt(store, &ChainPredicateReceiptValueInput {
        predicate: SEGMENT_NO_FORK_PREDICATE,
        decision: inspection::diagnose::fork_decision(input.diagnostics, input.fork_policy),
        subject_refs: input.discovered_heads,
        input_refs: input.verified_links,
        context_refs: &scope_refs,
        checks: &fork_checks,
    })?);
    if let Some(receipt_ref) = anchor_receipt_ref(store, input, &scope_refs)? {
        refs.push(receipt_ref);
    }
    if let Some(receipt_ref) = checkpoint_receipt_ref(store, input, &scope_refs)? {
        refs.push(receipt_ref);
    }
    debug_assert!(refs.len() >= 2);
    debug_assert!(refs.len() <= 4);
    Ok(refs)
}

fn anchor_receipt_ref<S: ChainArtifactStore>(
    store: &mut S,
    input: &SegmentPredicates<'_>,
    scope_refs: &[String],
) -> ChainResult<Option<String>, S> {
    let subjects = input.anchor_ref.into_iter().chain(input.expected_head).map(str::to_owned).collect::<Vec<_>>();
    if subjects.is_empty() {
        return Ok(None);
    }
    let checks = [ChainCheck::pass("anchor-descent"), ChainCheck::pass("head-binding")];
    let receipt_ref = store_chain_predicate_receipt(store, &ChainPredicateReceiptValueInput {
        predicate: DESCENDS_FROM_ANCHOR_PREDICATE,
        decision: inspection::diagnose::predicate_decision(
            input.diagnostics,
            input.fork_policy,
            inspection::diagnose::DESCENT_KINDS,
        ),
        subject_refs: &subjects,
        input_refs: input.verified_links,
        context_refs: scope_refs,
        checks: &checks,
    })?;
    debug_assert!(!subjects.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(Some(receipt_ref))
}

fn checkpoint_receipt_ref<S: ChainArtifactStore>(
    store: &mut S,
    input: &SegmentPredicates<'_>,
    scope_refs: &[String],
) -> ChainResult<Option<String>, S> {
    if input.anchor_ref.is_none() || input.expected_head.is_none() || input.decision != "pass" {
        return Ok(None);
    }
    let checks = [
        ChainCheck::pass("checkpoint-range-coverage"),
        ChainCheck::pass("verified-range"),
    ];
    let receipt_ref = store_chain_predicate_receipt(store, &ChainPredicateReceiptValueInput {
        predicate: CHECKPOINT_COVERS_RANGE_PREDICATE,
        decision: "pass",
        subject_refs: input.verified_links,
        input_refs: input.payload_refs,
        context_refs: scope_refs,
        checks: &checks,
    })?;
    Ok(Some(receipt_ref))
}

/// The context of every segment predicate: the ref of the chain's scope record.
pub(super) fn scope_context_refs(chain: &ChainScope) -> Vec<String> {
    vec![molten_preserves_core::build::canonical_hash(
        &codec::encode::chain_record(chain),
    )]
}
