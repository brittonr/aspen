//! Appending links and publishing anchors and checkpoints through a [`ChainArtifactStore`].

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Appends a link to its chain, or re-confirms an already stored link that is still the head.
///
/// A payload probe failure refuses the append as unavailable evidence rather than passing the store
/// failure through: the ledger read API does not distinguish not-found from I/O.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn append_chain_link<S: ChainArtifactStore>(
    store: &mut S,
    value: &molten_preserves_core::model::PackedValue,
) -> ChainResult<ChainAppend, S> {
    let link = parse_chain_link(value)?;
    let index = build_chain_index(store)?;
    store.probe(&link.payload.artifact_ref).map_err(|error| {
        KernelError::invalid(format!(
            "chain link payload {} is unavailable in ledger: {error}",
            link.payload.artifact_ref
        ))
    })?;
    let head_before = if index.links_by_ref.contains_key(&link.link_ref) {
        append::idempotent_head_before(&index, &link)?
    } else {
        let head_before = append::prior_head(&index, &link)?;
        import_expecting(store, value, ExpectedImport {
            expected_ref: &link.link_ref,
            what: "chain link",
        })?;
        head_before
    };
    let predicate_receipt_ref = verdicts::append_predicate_ref(store, &link, head_before.as_deref())?;
    let receipt_value = chain_append_receipt_value(&link, head_before.as_deref(), &predicate_receipt_ref);
    let receipt_ref = molten_preserves_core::build::canonical_hash(&receipt_value);
    import_expecting(store, &receipt_value, ExpectedImport {
        expected_ref: &receipt_ref,
        what: "chain append receipt",
    })?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!link.link_ref.is_empty());
    Ok(ChainAppend {
        payload_ref: link.payload.artifact_ref.clone(),
        head_after: link.link_ref.clone(),
        link_ref: link.link_ref,
        head_before,
        predicate_receipt_ref,
        receipt_ref,
        receipt_value,
    })
}

/// Publishes a trusted anchor at `link_ref` in `chain`.
pub fn publish_chain_anchor<S: ChainArtifactStore>(
    store: &mut S,
    chain: &ChainScope,
    link_ref: &str,
    policy_refs: &[String],
    producer: &ChainProducer,
) -> ChainResult<ChainAnchor, S> {
    let link = parse_chain_link(&read(store, link_ref)?)?;
    if &link.chain != chain {
        return Err(ChainError::Evidence(KernelError::invalid(format!(
            "anchor link {link_ref} belongs to {:?}, expected {:?}",
            link.chain, chain
        ))));
    }
    for policy_ref in policy_refs {
        rules::require_ref(policy_ref, molten_preserves_core::view::FieldLabel("anchor policy ref"))?;
    }
    rules::validate_producer(producer)?;
    let value = chain_anchor_value(chain, link_ref, policy_refs, producer);
    let imported_ref = store.import(&value).map_err(ChainError::Store)?;
    Ok(parse_chain_anchor(&read(store, &imported_ref)?)?)
}

/// Accepts a checkpoint over a verified, current range of its chain.
pub fn accept_chain_checkpoint<S: ChainArtifactStore>(
    store: &mut S,
    input: &ChainCheckpointInput,
) -> ChainResult<ChainCheckpoint, S> {
    rules::validate_checkpoint_input_refs(input)?;
    let index = build_chain_index(store)?;
    succession::validate_checkpoint_against_index(&index, input)?;
    let verify_value = read(store, &input.verify_receipt_ref)?;
    coverage::validate_checkpoint_verify_receipt(store, &verify_value, input)?;
    rules::validate_checkpoint_input_claims(input)?;
    let value = chain_checkpoint_value(input);
    let imported_ref = store.import(&value).map_err(ChainError::Store)?;
    Ok(parse_chain_checkpoint(&read(store, &imported_ref)?)?)
}

/// Reads `checkpoint_ref` and confirms it is in `chain`, names `expected_head`, and its head is
/// still the chain's only head.
pub fn validate_chain_checkpoint_freshness<S: ChainArtifactStore>(
    store: &S,
    chain: &ChainScope,
    checkpoint_ref: &str,
    expected_head: Option<&str>,
) -> ChainResult<ChainCheckpoint, S> {
    let checkpoint = parse_chain_checkpoint(&read(store, checkpoint_ref)?)?;
    succession::validate_checkpoint_claims(&checkpoint, chain, expected_head)?;
    let index = build_chain_index(store)?;
    succession::validate_checkpoint_is_head(&index, &checkpoint, chain)?;
    Ok(checkpoint)
}
