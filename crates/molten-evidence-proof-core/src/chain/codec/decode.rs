//! Chain link, predicate receipt, fork evidence, anchor and checkpoint parsers.

use super::fields::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn parse_chain_link(value: &molten_preserves_core::model::PackedValue) -> Result<ChainLink> {
    let link = record(value, "chain-link-v1", 9, "expected <chain-link-v1 ...>")?;
    require_schema(&link[0], molten_preserves_core::schema::EVIDENCE_CHAIN_LINK_SCHEMA, "chain link schema")?;
    let parsed = ChainLink {
        link_ref: molten_preserves_core::build::canonical_hash(value),
        chain: parse_chain(&link[1])?,
        sequence: record_u64(&link[2], "seq", "chain link sequence")?,
        previous_link_ref: parse_previous_link_ref(&link[3])?,
        payload: parse_payload(&link[4])?,
        context_refs: parse_context_refs(&link[5])?,
        producer: parse_producer(&link[6])?,
        trellis: parse_trellis(&link[7])?,
        checks: parse_checks(&link[8])?,
    };
    admission::rules::validate_chain_link_shape(&parsed)?;
    Ok(parsed)
}

pub fn parse_chain_predicate_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<ChainPredicateReceipt> {
    let receipt = record(value, "chain-predicate-receipt-v1", 7, "expected <chain-predicate-receipt-v1 ...>")?;
    require_schema(
        &receipt[0],
        molten_preserves_core::schema::EVIDENCE_CHAIN_PREDICATE_RECEIPT_SCHEMA,
        "chain predicate receipt schema",
    )?;
    let parsed = ChainPredicateReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        predicate: record_string(&receipt[1], "predicate", "chain predicate name")?,
        decision: record_string(&receipt[2], "decision", "chain predicate decision")?,
        subject_refs: record_ref_sequence(&receipt[3], "subjects")?,
        input_refs: record_ref_sequence(&receipt[4], "inputs")?,
        context_refs: record_ref_sequence(&receipt[5], "context")?,
        checks: parse_checks(&receipt[6])?,
    };
    admission::rules::validate_chain_predicate_receipt_shape(&parsed)?;
    Ok(parsed)
}

pub fn parse_chain_fork_evidence(value: &molten_preserves_core::model::PackedValue) -> Result<ChainForkEvidence> {
    let fork = record(value, "chain-fork-evidence-v1", 8, "expected <chain-fork-evidence-v1 ...>")?;
    require_schema(
        &fork[0],
        molten_preserves_core::schema::EVIDENCE_CHAIN_FORK_EVIDENCE_SCHEMA,
        "chain fork evidence schema",
    )?;
    let parsed = ChainForkEvidence {
        evidence_ref: molten_preserves_core::build::canonical_hash(value),
        chain: parse_chain(&fork[1])?,
        parent_ref: record_optional_ref(&fork[2], "parent")?,
        child_refs: record_ref_sequence(&fork[3], "children")?,
        selected_head: record_optional_ref(&fork[4], "selected-head")?,
        profile: record_string(&fork[5], "profile", "fork policy profile")?,
        decision: record_string(&fork[6], "decision", "fork policy decision")?,
        checks: parse_checks(&fork[7])?,
    };
    admission::rules::validate_chain_fork_evidence_shape(&parsed)?;
    Ok(parsed)
}

pub fn parse_chain_anchor(value: &molten_preserves_core::model::PackedValue) -> Result<ChainAnchor> {
    let anchor = record(value, "chain-anchor-v1", 6, "expected <chain-anchor-v1 ...>")?;
    require_schema(&anchor[0], molten_preserves_core::schema::EVIDENCE_CHAIN_ANCHOR_SCHEMA, "chain anchor schema")?;
    let parsed = ChainAnchor {
        anchor_ref: molten_preserves_core::build::canonical_hash(value),
        chain: parse_chain(&anchor[1])?,
        link_ref: record_string(&anchor[2], "anchor", "anchor link ref")?,
        policy_refs: record_ref_sequence(&anchor[3], "policy")?,
        producer: parse_producer(&anchor[4])?,
        checks: parse_checks(&anchor[5])?,
    };
    admission::rules::validate_chain_anchor_shape(&parsed)?;
    Ok(parsed)
}

pub fn parse_chain_checkpoint(value: &molten_preserves_core::model::PackedValue) -> Result<ChainCheckpoint> {
    let checkpoint = record(value, "chain-checkpoint-v2", 9, "expected <chain-checkpoint-v2 ...>")?;
    require_schema(
        &checkpoint[0],
        molten_preserves_core::schema::EVIDENCE_CHAIN_CHECKPOINT_SCHEMA,
        "chain checkpoint schema",
    )?;
    let range = record(&checkpoint[3], "range", 4, "chain checkpoint missing range record")?;
    let anchor_link_ref = record_string(&range[0], "anchor", "checkpoint range anchor")?;
    let head_ref = record_string(&range[1], "head", "checkpoint range head")?;
    let verify_receipt_ref = record_string(&range[2], "verify-receipt", "checkpoint range verify receipt")?;
    let range_predicate_ref = record_string(&range[3], "predicate", "checkpoint range predicate receipt")?;
    let parsed = ChainCheckpoint {
        checkpoint_ref: molten_preserves_core::build::canonical_hash(value),
        chain: parse_chain(&checkpoint[1])?,
        prior_checkpoint_ref: record_optional_ref(&checkpoint[2], "prior-checkpoint")?,
        anchor_link_ref,
        head_ref,
        verify_receipt_ref,
        range_predicate_ref,
        policy_refs: record_ref_sequence(&checkpoint[4], "policy")?,
        membership_refs: record_ref_sequence(&checkpoint[5], "membership")?,
        producer: parse_producer(&checkpoint[7])?,
        checks: parse_checks(&checkpoint[8])?,
    };
    parse_control_plane(&checkpoint[6])?;
    admission::rules::validate_chain_checkpoint_shape(&parsed)?;
    Ok(parsed)
}

fn parse_control_plane(value: &molten_preserves_core::model::PackedValue) -> Result<()> {
    let control = record(value, "control-plane", 2, "chain checkpoint missing control-plane record")?;
    let mode = record_string(&control[0], "mode", "checkpoint control-plane mode")?;
    if mode != CHECKPOINT_CONTROL_PLANE_MODE {
        return Err(EvidenceError::invalid(format!(
            "unsupported checkpoint control-plane mode {mode}; expected {CHECKPOINT_CONTROL_PLANE_MODE}"
        )));
    }
    let command = record_string(&control[1], "command", "checkpoint control-plane command")?;
    if command != "accept-chain-head" {
        return Err(EvidenceError::invalid(format!(
            "unsupported checkpoint control-plane command {command}; expected accept-chain-head"
        )));
    }
    Ok(())
}

fn parse_previous_link_ref(value: &molten_preserves_core::model::PackedValue) -> Result<Option<String>> {
    let prev = record(value, "prev", 1, "chain link missing prev record")?;
    optional_ref(&prev[0], "previous link ref", "chain link prev must be <none> or <some ref>")
}

pub(crate) fn parse_chain(value: &molten_preserves_core::model::PackedValue) -> Result<ChainScope> {
    let chain = record(value, "chain", 3, "chain link missing chain record")?;
    Ok(ChainScope {
        scope: record_string(&chain[0], "scope", "chain scope")?,
        id: record_string(&chain[1], "id", "chain id")?,
        epoch: record_string(&chain[2], "epoch", "chain epoch")?,
    })
}

fn parse_payload(value: &molten_preserves_core::model::PackedValue) -> Result<ChainPayload> {
    let payload = record(value, "payload", 3, "chain link missing payload record")?;
    Ok(ChainPayload {
        kind: record_string(&payload[0], "kind", "payload kind")?,
        artifact_ref: record_string(&payload[1], "ref", "payload ref")?,
        schema: record_string(&payload[2], "schema", "payload schema")?,
    })
}

fn parse_context_refs(value: &molten_preserves_core::model::PackedValue) -> Result<Vec<ChainContextRef>> {
    let context = record(value, "context", 1, "chain link missing context record")?;
    let items = crate::packed::items(&context[0])
        .ok_or_else(|| EvidenceError::invalid("chain link context must be a sequence"))?;
    items
        .iter()
        .map(|item| {
            let context_ref = record(item, "ref", 2, "chain context item must be <ref label artifact-ref>")?;
            Ok(ChainContextRef {
                label: required_string(&context_ref[0], "context ref label")?,
                artifact_ref: required_string(&context_ref[1], "context artifact ref")?,
            })
        })
        .collect()
}

fn parse_producer(value: &molten_preserves_core::model::PackedValue) -> Result<ChainProducer> {
    let producer = record(value, "producer", 2, "chain link missing producer record")?;
    Ok(ChainProducer {
        id: record_string(&producer[0], "id", "producer id")?,
        key_ref: record_string(&producer[1], "key", "producer key ref")?,
    })
}

fn parse_trellis(value: &molten_preserves_core::model::PackedValue) -> Result<ChainTrellisEvidence> {
    let trellis = record(value, "trellis", 3, "chain link missing trellis record")?;
    Ok(ChainTrellisEvidence {
        predicate: record_string(&trellis[0], "predicate", "trellis predicate")?,
        input_ref: record_string(&trellis[1], "input", "trellis predicate input ref")?,
        decision: record_string(&trellis[2], "decision", "trellis decision")?,
    })
}

fn parse_checks(value: &molten_preserves_core::model::PackedValue) -> Result<Vec<ChainCheck>> {
    let checks = record(value, "checks", 1, "chain link missing checks record")?;
    let items = crate::packed::items(&checks[0])
        .ok_or_else(|| EvidenceError::invalid("chain link checks must be a sequence"))?;
    items
        .iter()
        .map(|item| {
            let check = record(item, "check", 2, "chain check item must be <check name decision>")?;
            Ok(ChainCheck {
                name: required_string(&check[0], "check name")?,
                decision: required_string(&check[1], "check decision")?,
            })
        })
        .collect()
}
