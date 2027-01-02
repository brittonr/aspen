//! Chain link, predicate receipt, fork evidence, anchor and checkpoint parsers.

use molten_preserves_core::view::*;

use super::fields::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn parse_chain_link(value: &molten_preserves_core::model::PackedValue) -> Result<ChainLink> {
    let link = record(value, RecordShape {
        label: "chain-link-v1",
        arity: 9,
        missing: "expected <chain-link-v1 ...>",
    })?;
    require_schema(
        &link[0],
        molten_preserves_core::schema::EVIDENCE_CHAIN_LINK_SCHEMA,
        FieldLabel("chain link schema"),
    )?;
    let parsed = ChainLink {
        link_ref: molten_preserves_core::build::canonical_hash(value),
        chain: parse_chain(&link[1])?,
        sequence: record_u64(&link[2], RecordField {
            record: "seq",
            field: "chain link sequence",
        })?,
        previous_link_ref: parse_previous_link_ref(&link[3])?,
        payload: parse_payload(&link[4])?,
        context_refs: parse_context_refs(&link[5])?,
        producer: parse_producer(&link[6])?,
        trellis: parse_trellis(&link[7])?,
        checks: parse_checks(&link[8])?,
    };
    admission::rules::validate_chain_link_shape(&parsed)?;
    debug_assert!(!parsed.link_ref.is_empty());
    debug_assert_eq!(link.len(), 9);
    Ok(parsed)
}

pub fn parse_chain_predicate_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<ChainPredicateReceipt> {
    let receipt = record(value, RecordShape {
        label: "chain-predicate-receipt-v1",
        arity: 7,
        missing: "expected <chain-predicate-receipt-v1 ...>",
    })?;
    require_schema(
        &receipt[0],
        molten_preserves_core::schema::EVIDENCE_CHAIN_PREDICATE_RECEIPT_SCHEMA,
        FieldLabel("chain predicate receipt schema"),
    )?;
    let parsed = ChainPredicateReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        predicate: record_string(&receipt[1], RecordField {
            record: "predicate",
            field: "chain predicate name",
        })?,
        decision: record_string(&receipt[2], RecordField {
            record: "decision",
            field: "chain predicate decision",
        })?,
        subject_refs: record_ref_sequence(&receipt[3], "subjects")?,
        input_refs: record_ref_sequence(&receipt[4], "inputs")?,
        context_refs: record_ref_sequence(&receipt[5], "context")?,
        checks: parse_checks(&receipt[6])?,
    };
    admission::rules::validate_chain_predicate_receipt_shape(&parsed)?;
    debug_assert!(!parsed.receipt_ref.is_empty());
    debug_assert_eq!(receipt.len(), 7);
    Ok(parsed)
}

pub fn parse_chain_fork_record(value: &molten_preserves_core::model::PackedValue) -> Result<ChainForkRecord> {
    let fork = record(value, RecordShape {
        label: "chain-fork-evidence-v1",
        arity: 8,
        missing: "expected <chain-fork-evidence-v1 ...>",
    })?;
    require_schema(
        &fork[0],
        molten_preserves_core::schema::EVIDENCE_CHAIN_FORK_EVIDENCE_SCHEMA,
        FieldLabel("chain fork evidence schema"),
    )?;
    let parsed = ChainForkRecord {
        evidence_ref: molten_preserves_core::build::canonical_hash(value),
        chain: parse_chain(&fork[1])?,
        parent_ref: record_optional_ref(&fork[2], "parent")?,
        child_refs: record_ref_sequence(&fork[3], "children")?,
        selected_head: record_optional_ref(&fork[4], "selected-head")?,
        profile: record_string(&fork[5], RecordField {
            record: "profile",
            field: "fork policy profile",
        })?,
        decision: record_string(&fork[6], RecordField {
            record: "decision",
            field: "fork policy decision",
        })?,
        checks: parse_checks(&fork[7])?,
    };
    admission::rules::validate_chain_fork_record_shape(&parsed)?;
    debug_assert!(!parsed.evidence_ref.is_empty());
    debug_assert!(parsed.child_refs.len() >= 2);
    Ok(parsed)
}

pub fn parse_chain_anchor(value: &molten_preserves_core::model::PackedValue) -> Result<ChainAnchor> {
    let anchor = record(value, RecordShape {
        label: "chain-anchor-v1",
        arity: 6,
        missing: "expected <chain-anchor-v1 ...>",
    })?;
    require_schema(
        &anchor[0],
        molten_preserves_core::schema::EVIDENCE_CHAIN_ANCHOR_SCHEMA,
        FieldLabel("chain anchor schema"),
    )?;
    let parsed = ChainAnchor {
        anchor_ref: molten_preserves_core::build::canonical_hash(value),
        chain: parse_chain(&anchor[1])?,
        link_ref: record_string(&anchor[2], RecordField {
            record: "anchor",
            field: "anchor link ref",
        })?,
        policy_refs: record_ref_sequence(&anchor[3], "policy")?,
        producer: parse_producer(&anchor[4])?,
        checks: parse_checks(&anchor[5])?,
    };
    admission::rules::validate_chain_anchor_shape(&parsed)?;
    debug_assert!(!parsed.anchor_ref.is_empty());
    debug_assert_eq!(anchor.len(), 6);
    Ok(parsed)
}

pub fn parse_chain_checkpoint(value: &molten_preserves_core::model::PackedValue) -> Result<ChainCheckpoint> {
    let checkpoint = record(value, RecordShape {
        label: "chain-checkpoint-v2",
        arity: 9,
        missing: "expected <chain-checkpoint-v2 ...>",
    })?;
    require_schema(
        &checkpoint[0],
        molten_preserves_core::schema::EVIDENCE_CHAIN_CHECKPOINT_SCHEMA,
        FieldLabel("chain checkpoint schema"),
    )?;
    let range = record(&checkpoint[3], RecordShape {
        label: "range",
        arity: 4,
        missing: "chain checkpoint missing range record",
    })?;
    let anchor_link_ref = record_string(&range[0], RecordField {
        record: "anchor",
        field: "checkpoint range anchor",
    })?;
    let head_ref = record_string(&range[1], RecordField {
        record: "head",
        field: "checkpoint range head",
    })?;
    let verify_receipt_ref = record_string(&range[2], RecordField {
        record: "verify-receipt",
        field: "checkpoint range verify receipt",
    })?;
    let range_predicate_ref = record_string(&range[3], RecordField {
        record: "predicate",
        field: "checkpoint range predicate receipt",
    })?;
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
    debug_assert!(!parsed.checkpoint_ref.is_empty());
    debug_assert_eq!(checkpoint.len(), 9);
    Ok(parsed)
}

fn parse_control_plane(value: &molten_preserves_core::model::PackedValue) -> Result<()> {
    let control = record(value, RecordShape {
        label: "control-plane",
        arity: 2,
        missing: "chain checkpoint missing control-plane record",
    })?;
    let mode = record_string(&control[0], RecordField {
        record: "mode",
        field: "checkpoint control-plane mode",
    })?;
    if mode != CHECKPOINT_CONTROL_PLANE_MODE {
        return Err(KernelError::invalid(format!(
            "unsupported checkpoint control-plane mode {mode}; expected {CHECKPOINT_CONTROL_PLANE_MODE}"
        )));
    }
    let command = record_string(&control[1], RecordField {
        record: "command",
        field: "checkpoint control-plane command",
    })?;
    if command != "accept-chain-head" {
        return Err(KernelError::invalid(format!(
            "unsupported checkpoint control-plane command {command}; expected accept-chain-head"
        )));
    }
    debug_assert_eq!(mode, CHECKPOINT_CONTROL_PLANE_MODE);
    debug_assert_eq!(command, "accept-chain-head");
    Ok(())
}

fn parse_previous_link_ref(value: &molten_preserves_core::model::PackedValue) -> Result<Option<String>> {
    let prev = record(value, RecordShape {
        label: "prev",
        arity: 1,
        missing: "chain link missing prev record",
    })?;
    optional_ref(&prev[0], FieldLabel("previous link ref"), "chain link prev must be <none> or <some ref>")
}

pub(crate) fn parse_chain(value: &molten_preserves_core::model::PackedValue) -> Result<ChainScope> {
    let chain = record(value, RecordShape {
        label: "chain",
        arity: 3,
        missing: "chain link missing chain record",
    })?;
    let parsed = ChainScope {
        scope: record_string(&chain[0], RecordField {
            record: "scope",
            field: "chain scope",
        })?,
        id: record_string(&chain[1], RecordField {
            record: "id",
            field: "chain id",
        })?,
        epoch: record_string(&chain[2], RecordField {
            record: "epoch",
            field: "chain epoch",
        })?,
    };
    debug_assert_eq!(chain.len(), 3);
    debug_assert!(!parsed.scope.is_empty());
    Ok(parsed)
}

fn parse_payload(value: &molten_preserves_core::model::PackedValue) -> Result<ChainPayload> {
    let payload = record(value, RecordShape {
        label: "payload",
        arity: 3,
        missing: "chain link missing payload record",
    })?;
    let parsed = ChainPayload {
        kind: record_string(&payload[0], RecordField {
            record: "kind",
            field: "payload kind",
        })?,
        artifact_ref: record_string(&payload[1], RecordField {
            record: "ref",
            field: "payload ref",
        })?,
        schema: record_string(&payload[2], RecordField {
            record: "schema",
            field: "payload schema",
        })?,
    };
    debug_assert_eq!(payload.len(), 3);
    debug_assert!(!parsed.artifact_ref.is_empty());
    Ok(parsed)
}
