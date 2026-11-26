
pub fn parse_chain_checkpoint(value: &IoValue) -> Result<ChainCheckpoint> {
    let checkpoint = value
        .collect_simple_record("chain-checkpoint-v2", Some(9))
        .ok_or_else(|| MoltenError::invalid_harness("expected <chain-checkpoint-v2 ...>"))?;
    require_schema(&checkpoint[0], EVIDENCE_CHAIN_CHECKPOINT_SCHEMA, "chain checkpoint schema")?;
    let range = parse_checkpoint_range(&checkpoint[3])?;
    let parsed = ChainCheckpoint {
        checkpoint_ref: canonical_hash(value)?,
        chain: parse_chain(&checkpoint[1])?,
        prior_checkpoint_ref: record_optional_ref(&checkpoint[2], "prior-checkpoint")?,
        anchor_link_ref: range.0,
        head_ref: range.1,
        verify_receipt_ref: range.2,
        range_predicate_ref: range.3,
        policy_refs: record_ref_sequence(&checkpoint[4], "policy")?,
        membership_refs: record_ref_sequence(&checkpoint[5], "membership")?,
        producer: parse_producer(&checkpoint[7])?,
        checks: parse_checks(&checkpoint[8])?,
    };
    parse_control_plane(&checkpoint[6])?;
    validate_chain_checkpoint_shape(&parsed)?;
    Ok(parsed)
}

pub fn validate_genesis(link: &ChainLink) -> Result<()> {
    molten_evidence_proof_core::chain::validate_genesis(link).map_err(evidence_failure)
}

pub fn validate_append(previous: &ChainLink, link: &ChainLink) -> Result<()> {
    molten_evidence_proof_core::chain::validate_append(previous, link).map_err(evidence_failure)
}

fn validate_checkpoint_input(root: &Path, input: &ChainCheckpointInput) -> Result<()> {
    validate::validate_checkpoint_input_refs(input).map_err(evidence_failure)?;
    let index = build_chain_index(root)?;
    checkpoint::validate_checkpoint_against_index(&index, input).map_err(evidence_failure)?;
    let verify_value = crate::ledger::read_artifact(root, &input.verify_receipt_ref)?;
    validate_checkpoint_verify_receipt(CheckpointVerifyReceiptValidationInput {
        root,
        value: &verify_value,
        chain: &input.chain,
        anchor_link_ref: &input.anchor_link_ref,
        head_ref: &input.head_ref,
        range_predicate_ref: &input.range_predicate_ref,
    })?;
    validate::validate_checkpoint_input_claims(input).map_err(evidence_failure)
}

fn validate_checkpoint_verify_receipt(input: CheckpointVerifyReceiptValidationInput<'_>) -> Result<()> {
    let receipt = input
        .value
        .collect_simple_record("chain-verify-receipt-v1", Some(11))
        .ok_or_else(|| MoltenError::invalid_harness("expected chain verify receipt for checkpoint"))?;
    let root = input.root;
    let chain = input.chain;
    let anchor_link_ref = input.anchor_link_ref;
    let head_ref = input.head_ref;
    let range_predicate_ref = input.range_predicate_ref;
    require_schema(&receipt[0], EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA, "chain verify receipt schema")?;
    let decision = record_string(&receipt[1], "decision", "chain verify decision")?;
    if decision != "pass" {
        return Err(MoltenError::invalid_harness(format!(
            "checkpoint verify receipt decision must be pass, got {decision}"
        )));
    }
    let receipt_chain = parse_chain(&receipt[2])?;
    if &receipt_chain != chain {
        return Err(MoltenError::invalid_harness(format!(
            "checkpoint verify receipt chain {:?} does not match {:?}",
            receipt_chain, chain
        )));
    }
    let anchor = record_optional_ref(&receipt[3], "anchor")?
        .ok_or_else(|| MoltenError::invalid_harness("checkpoint verify receipt must name an anchor"))?;
    if anchor != anchor_link_ref {
        return Err(MoltenError::invalid_harness(format!(
            "checkpoint verify receipt anchor {anchor} does not match {anchor_link_ref}"
        )));
    }
    let expected_head = record_optional_ref(&receipt[4], "expected-head")?
        .ok_or_else(|| MoltenError::invalid_harness("checkpoint verify receipt must name expected head"))?;
    if expected_head != head_ref {
        return Err(MoltenError::invalid_harness(format!(
            "checkpoint verify receipt head {expected_head} does not match {head_ref}"
        )));
    }
    validate_range_binding(RangeBindingInput {
        root,
        value: input.value,
        chain,
        anchor_link_ref,
        head_ref,
        range_predicate_ref,
    })
}
