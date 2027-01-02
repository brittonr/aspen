//! Binding a checkpoint to the passing verify receipt and range predicate that cover its range.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const NOT_A_VERIFY_RECEIPT: &str = "expected chain verify receipt for checkpoint";

/// The verify receipt passes for the checkpoint's chain, anchor and head, and binds a passing
/// range predicate over exactly that range.
pub(super) fn validate_checkpoint_verify_receipt<S: ChainArtifactStore>(
    store: &S,
    value: &molten_preserves_core::model::PackedValue,
    input: &ChainCheckpointInput,
) -> ChainResult<(), S> {
    let receipt = codec::fields::record(value, codec::fields::RecordShape {
        label: "chain-verify-receipt-v1",
        arity: 11,
        missing: NOT_A_VERIFY_RECEIPT,
    })?;
    codec::fields::require_schema(
        &receipt[0],
        molten_preserves_core::schema::EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("chain verify receipt schema"),
    )?;
    let decision = codec::fields::record_string(&receipt[1], molten_preserves_core::view::RecordField {
        record: "decision",
        field: "chain verify decision",
    })?;
    if decision != "pass" {
        return Err(invalid(format!("checkpoint verify receipt decision must be pass, got {decision}")).into());
    }
    let receipt_chain = codec::decode::parse_chain(&receipt[2])?;
    if receipt_chain != input.chain {
        return Err(invalid(format!(
            "checkpoint verify receipt chain {:?} does not match {:?}",
            receipt_chain, input.chain
        ))
        .into());
    }
    let anchor = codec::fields::record_optional_ref(&receipt[3], "anchor")?
        .ok_or_else(|| invalid("checkpoint verify receipt must name an anchor"))?;
    if anchor != input.anchor_link_ref {
        return Err(invalid(format!(
            "checkpoint verify receipt anchor {anchor} does not match {}",
            input.anchor_link_ref
        ))
        .into());
    }
    let expected_head = codec::fields::record_optional_ref(&receipt[4], "expected-head")?
        .ok_or_else(|| invalid("checkpoint verify receipt must name expected head"))?;
    if expected_head != input.head_ref {
        return Err(invalid(format!(
            "checkpoint verify receipt head {expected_head} does not match {}",
            input.head_ref
        ))
        .into());
    }
    debug_assert_eq!(decision, "pass");
    debug_assert_eq!(expected_head, input.head_ref);
    validate_range_binding(store, receipt, input)
}

/// A range predicate read failure refuses the checkpoint as unavailable evidence rather than
/// passing the store failure through: the ledger read API does not distinguish not-found from I/O.
fn validate_range_binding<S: ChainArtifactStore>(
    store: &S,
    receipt: &[molten_preserves_core::model::PackedValue],
    input: &ChainCheckpointInput,
) -> ChainResult<(), S> {
    let range_predicate_ref = input.range_predicate_ref.as_str();
    let predicate_refs = codec::fields::record_ref_sequence(&receipt[8], "predicates")?;
    if !predicate_refs.iter().any(|predicate_ref| predicate_ref == range_predicate_ref) {
        return Err(
            invalid(format!("checkpoint verify receipt does not bind range predicate {range_predicate_ref}")).into()
        );
    }
    let predicate_value = store.read(range_predicate_ref).map_err(|error| {
        invalid(format!("checkpoint range predicate {range_predicate_ref} is unavailable in ledger: {error}"))
    })?;
    let predicate = parse_chain_predicate_receipt(&predicate_value)?;
    if predicate.predicate != CHECKPOINT_COVERS_RANGE_PREDICATE || predicate.decision != "pass" {
        return Err(invalid(format!(
            "checkpoint range predicate {range_predicate_ref} must be a passing {CHECKPOINT_COVERS_RANGE_PREDICATE} receipt"
        ))
        .into());
    }
    debug_assert_eq!(predicate.predicate, CHECKPOINT_COVERS_RANGE_PREDICATE);
    debug_assert_eq!(predicate.decision, "pass");
    Ok(require_range_matches(receipt, input, &predicate)?)
}

fn require_range_matches(
    receipt: &[molten_preserves_core::model::PackedValue],
    input: &ChainCheckpointInput,
    predicate: &ChainPredicateReceipt,
) -> Result<()> {
    let range_predicate_ref = input.range_predicate_ref.as_str();
    let verified_links = codec::fields::record_ref_sequence(&receipt[6], "verified-links")?;
    if verified_links.first() != Some(&input.anchor_link_ref) {
        return Err(invalid("checkpoint verify receipt segment does not begin at anchor"));
    }
    if verified_links.last() != Some(&input.head_ref) {
        return Err(invalid("checkpoint verify receipt segment does not end at head"));
    }
    let payload_refs = codec::fields::record_ref_sequence(&receipt[7], "payloads")?;
    if predicate.subject_refs != verified_links {
        return Err(invalid(format!(
            "checkpoint range predicate {range_predicate_ref} subjects do not match verified range"
        )));
    }
    if predicate.input_refs != payload_refs {
        return Err(invalid(format!(
            "checkpoint range predicate {range_predicate_ref} inputs do not match verified payload refs"
        )));
    }
    if predicate.context_refs != verdicts::scope_context_refs(&input.chain) {
        return Err(invalid(format!(
            "checkpoint range predicate {range_predicate_ref} context does not match checkpoint chain scope"
        )));
    }
    debug_assert_eq!(predicate.subject_refs, verified_links);
    debug_assert_eq!(predicate.input_refs, payload_refs);
    Ok(())
}

fn invalid(message: impl Into<String>) -> KernelError {
    KernelError::invalid(message)
}
