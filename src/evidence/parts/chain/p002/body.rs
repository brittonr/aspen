pub fn chain_link_value(input: &ChainLinkInput) -> IoValue {
    let context_refs = input
        .context_refs
        .iter()
        .map(|context| record("ref", vec![string(&context.label), string(&context.artifact_ref)]))
        .collect();
    let checks = input
        .checks
        .iter()
        .map(|check| record("check", vec![string(&check.name), string(&check.decision)]))
        .collect();

    record("chain-link-v1", vec![
        string(EVIDENCE_CHAIN_LINK_SCHEMA),
        record("chain", vec![
            record("scope", vec![string(&input.chain.scope)]),
            record("id", vec![string(&input.chain.id)]),
            record("epoch", vec![string(&input.chain.epoch)]),
        ]),
        record("seq", vec![u64_value(input.sequence)]),
        record("prev", vec![optional_ref_value(input.previous_link_ref.as_deref())]),
        record("payload", vec![
            record("kind", vec![string(&input.payload.kind)]),
            record("ref", vec![string(&input.payload.artifact_ref)]),
            record("schema", vec![string(&input.payload.schema)]),
        ]),
        record("context", vec![sequence(context_refs)]),
        record("producer", vec![
            record("id", vec![string(&input.producer.id)]),
            record("key", vec![string(&input.producer.key_ref)]),
        ]),
        record("trellis", vec![
            record("predicate", vec![string(&input.trellis.predicate)]),
            record("input", vec![string(&input.trellis.input_ref)]),
            record("decision", vec![string(&input.trellis.decision)]),
        ]),
        record("checks", vec![sequence(checks)]),
    ])
}

pub fn chain_link_ref(value: &IoValue) -> Result<String> {
    canonical_hash(value)
}

pub fn build_chain_index(root: &Path) -> Result<ChainIndex> {
    let mut index = ChainIndex::default();
    for entry in crate::ledger::list_artifacts(root)? {
        let value = crate::ledger::read_artifact(root, &entry.artifact_ref)?;
        let entry_ref = entry.artifact_ref.as_str();
        let indexed = match entry.artifact_kind.as_str() {
            "chain-link" => index.insert_link(entry_ref, parse_chain_link(&value)?),
            "chain-predicate-receipt" => index.insert_predicate_receipt(entry_ref, parse_chain_predicate_receipt(&value)?),
            "chain-fork-evidence" => index.insert_fork_evidence(entry_ref, parse_chain_fork_evidence(&value)?),
            "chain-anchor" => index.insert_anchor(entry_ref, parse_chain_anchor(&value)?),
            "chain-checkpoint" => index.insert_checkpoint(entry_ref, parse_chain_checkpoint(&value)?),
            _ => Ok(()),
        };
        indexed.map_err(evidence_failure)?;
    }
    index.finish_heads().map_err(evidence_failure)?;
    Ok(index)
}

fn prior_head(index: &ChainIndex, link: &ChainLink) -> Result<Option<String>> {
    molten_evidence_proof_core::chain::append::prior_head(index, link).map_err(evidence_failure)
}

fn idempotent_head_before(index: &ChainIndex, link: &ChainLink) -> Result<Option<String>> {
    molten_evidence_proof_core::chain::append::idempotent_head_before(index, link).map_err(evidence_failure)
}

fn append_predicate_ref(root: &Path, link: &ChainLink, head_before: Option<&str>) -> Result<String> {
    let predicate = if head_before.is_some() {
        APPEND_VALID_PREDICATE
    } else {
        GENESIS_VALID_PREDICATE
    };
    let predicate_subject_refs = vec![link.link_ref.clone()];
    let predicate_input_refs = predicate_input_refs(link);
    let predicate_context_refs = predicate_context_refs(link);
    let predicate_checks = vec![
        ChainCheck::pass("trellis-bounded-predicate"),
        ChainCheck::pass("predicate-decision-binding"),
    ];
    store_chain_predicate_receipt(StoreChainPredicateReceiptInput {
        root,
        receipt: ChainPredicateReceiptValueInput {
            predicate,
            decision: "pass",
            subject_refs: &predicate_subject_refs,
            input_refs: &predicate_input_refs,
            context_refs: &predicate_context_refs,
            checks: &predicate_checks,
        },
    })
}
