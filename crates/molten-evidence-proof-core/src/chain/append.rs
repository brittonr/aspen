//! Append admission against the chain index: the head a new link advances, or the head an
//! idempotent re-append already reached.

use super::index::ChainIndex;
use super::model::ChainLink;
use super::validate::validate_append;
use super::validate::validate_genesis;
use crate::error::EvidenceError;
use crate::error::Result;

/// The current head a new `link` advances: its previous link, or `None` for a genesis link.
pub fn prior_head(index: &ChainIndex, link: &ChainLink) -> Result<Option<String>> {
    let Some(previous_ref) = &link.previous_link_ref else {
        validate_genesis(link)?;
        let current_heads = index.heads_for_chain(&link.chain);
        if !current_heads.is_empty() {
            return Err(EvidenceError::invalid(format!(
                "genesis append has stale chain head for {:?}: existing heads {:?}",
                link.chain, current_heads
            )));
        }
        ensure_sequence_unoccupied(index, link)?;
        return Ok(None);
    };
    let previous = index.links_by_ref.get(previous_ref).ok_or_else(|| {
        EvidenceError::invalid(format!("append previous link {previous_ref} is unavailable in ledger"))
    })?;
    validate_append(previous, link)?;
    let children = index.children_for_parent(previous_ref);
    if !children.is_empty() {
        return Err(EvidenceError::invalid(format!(
            "unexpected fork for parent {previous_ref}: existing children {:?}",
            children
        )));
    }
    let current_heads = index.heads_for_chain(&link.chain);
    if current_heads != [previous_ref.clone()] {
        return Err(EvidenceError::invalid(format!(
            "stale chain head for {:?}: expected current head {}, found {:?}",
            link.chain, previous_ref, current_heads
        )));
    }
    ensure_sequence_unoccupied(index, link)?;
    Ok(Some(previous_ref.clone()))
}

/// The head before an already-stored `link`, accepted only while that link is the current head.
pub fn idempotent_head_before(index: &ChainIndex, link: &ChainLink) -> Result<Option<String>> {
    if let Some(previous_ref) = &link.previous_link_ref {
        let previous = index.links_by_ref.get(previous_ref).ok_or_else(|| {
            EvidenceError::invalid(format!("existing append previous link {previous_ref} is unavailable in ledger"))
        })?;
        validate_append(previous, link)?;
    } else {
        validate_genesis(link)?;
    }

    let current_heads = index.heads_for_chain(&link.chain);
    if current_heads == [link.link_ref.clone()] {
        return Ok(link.previous_link_ref.clone());
    }
    Err(EvidenceError::invalid(format!(
        "chain link {} is already present but is not the current chain head for {:?}: current heads {:?}",
        link.link_ref, link.chain, current_heads
    )))
}

/// The refs an append predicate receipt names as inputs: previous link, payload, trellis input.
pub fn predicate_input_refs(link: &ChainLink) -> Vec<String> {
    let mut refs = Vec::with_capacity(3);
    if let Some(previous_link_ref) = &link.previous_link_ref {
        refs.push(previous_link_ref.clone());
    }
    refs.push(link.payload.artifact_ref.clone());
    refs.push(link.trellis.input_ref.clone());
    refs
}

/// The refs an append predicate receipt names as context: the link's context refs.
pub fn predicate_context_refs(link: &ChainLink) -> Vec<String> {
    link.context_refs.iter().map(|context| context.artifact_ref.clone()).collect()
}

fn ensure_sequence_unoccupied(index: &ChainIndex, link: &ChainLink) -> Result<()> {
    let occupants = index.links_for_sequence(&link.chain, link.sequence);
    if occupants.is_empty() {
        Ok(())
    } else {
        Err(EvidenceError::invalid(format!(
            "chain sequence {} for {:?} is already occupied by {:?}",
            link.sequence, link.chain, occupants
        )))
    }
}
