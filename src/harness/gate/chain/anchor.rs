use super::super::*;

#[derive(Clone, Copy)]
pub(in super::super) struct PassEvidenceRefs<'a> {
    pub(in super::super) report_ref: &'a str,
    pub(in super::super) suite_ref: &'a str,
    pub(in super::super) final_state_hash: &'a str,
    pub(in super::super) profile: &'a str,
}

pub(in super::super) fn build_gate_chain_evidence(refs: PassEvidenceRefs<'_>) -> Result<ChainEvidence> {
    let link = pass_link(refs)?;
    let predicates = pass_predicates(&link)?;
    let artifacts = pass_artifacts(&link, &predicates, refs.suite_ref)?;
    Ok(ChainEvidence {
        link_ref: link.link_ref,
        anchor_ref: artifacts.anchor_ref,
        verify_receipt_ref: artifacts.verify_ref,
        checkpoint_ref: artifacts.checkpoint_ref,
        range_predicate_ref: predicates.range_ref,
        predicate_receipt_refs: predicates.refs,
        link_value: link.link_value,
        anchor_value: artifacts.anchor_value,
        verify_receipt_value: artifacts.verify_value,
        checkpoint_value: artifacts.checkpoint_value,
        predicate_values: predicates.values,
    })
}

pub(in super::super) fn pass_link(refs: PassEvidenceRefs<'_>) -> Result<PassLink> {
    let chain = crate::lineage::ChainScope::new("harness-pass-evidence", refs.report_ref, refs.profile);
    let producer_key_ref = canonical_hash(&record("gate-chain-producer-key", vec![string("molten")]))?;
    let producer = crate::lineage::ChainProducer::new("molten-gate", producer_key_ref);
    let trellis_input_ref = canonical_hash(&record("gate-chain-input", vec![
        string(refs.report_ref),
        string(refs.suite_ref),
        string(refs.final_state_hash),
    ]))?;
    let link_value = crate::lineage::chain_link_value(&crate::lineage::ChainLinkInput::genesis(
        chain.clone(),
        crate::lineage::ChainPayload::new("harness-report", refs.report_ref, HARNESS_REPORT_SCHEMA),
        vec![
            crate::lineage::ChainContextRef::new("suite", refs.suite_ref),
            crate::lineage::ChainContextRef::new("final-state", refs.final_state_hash),
        ],
        producer.clone(),
        trellis_input_ref,
    ))?;
    let link = crate::lineage::parse_chain_link(&link_value)?;
    let link_ref = link.link_ref.clone();
    let scope_context_ref = canonical_hash(&record("gate-chain-scope", vec![
        string(&chain.scope),
        string(&chain.id),
        string(&chain.epoch),
    ]))?;
    debug_assert_eq!(link.payload.artifact_ref, refs.report_ref);
    debug_assert!(!link_ref.is_empty());
    Ok(PassLink {
        chain,
        producer,
        link_ref: link_ref.clone(),
        link_value,
        payload_refs: vec![refs.report_ref.to_string()],
        subject_refs: vec![link_ref],
        context_refs: vec![
            scope_context_ref,
            refs.suite_ref.to_string(),
            refs.final_state_hash.to_string(),
        ],
    })
}

pub(in super::super) fn pass_predicate(input: Pred<'_>) -> Result<IoValue> {
    crate::lineage::chain_predicate_receipt_value(&crate::lineage::ChainPredicateReceiptValueInput {
        predicate: input.predicate,
        decision: "pass",
        subject_refs: input.subject_refs,
        input_refs: input.input_refs,
        context_refs: input.context_refs,
        checks: input.checks,
    })
}

#[derive(Clone, Copy)]
pub(in super::super) struct LinkContextRefs<'a> {
    pub(in super::super) report_ref: &'a str,
    pub(in super::super) suite_ref: &'a str,
    pub(in super::super) final_state_hash: &'a str,
}

pub(in super::super) fn require_link_context(
    link: &crate::lineage::ChainLink,
    refs: LinkContextRefs<'_>,
) -> Result<()> {
    if link.payload.artifact_ref != refs.report_ref {
        return Err(Failure::invalid_harness("gate chain evidence payload does not bind the gate report ref"));
    }
    if !link
        .context_refs
        .iter()
        .any(|context| context.label == "suite" && context.artifact_ref == refs.suite_ref)
    {
        return Err(Failure::invalid_harness("gate chain evidence context does not bind the gate suite ref"));
    }
    if !link
        .context_refs
        .iter()
        .any(|context| context.label == "final-state" && context.artifact_ref == refs.final_state_hash)
    {
        return Err(Failure::invalid_harness("gate chain evidence context does not bind the gate final state ref"));
    }
    debug_assert_eq!(link.payload.artifact_ref, refs.report_ref);
    debug_assert!(link.context_refs.len() >= 2);
    Ok(())
}
