//! Checkpoint admission against the chain index: prior checkpoint succession, range endpoints,
//! head freshness and descent from the prior checkpoint head.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Binds a checkpoint input to the index: prior checkpoint, anchor and head links, and freshness.
pub fn validate_checkpoint_against_index(index: &ChainIndex, input: &ChainCheckpointInput) -> Result<()> {
    validate_checkpoint_prior(index, input)?;
    require_chain_link(
        index,
        &input.chain,
        &input.anchor_link_ref,
        molten_preserves_core::view::FieldLabel("checkpoint anchor link"),
    )?;
    require_chain_link(
        index,
        &input.chain,
        &input.head_ref,
        molten_preserves_core::view::FieldLabel("checkpoint head"),
    )?;
    let heads = index.heads_for_chain(&input.chain);
    if heads == [input.head_ref.clone()] {
        debug_assert_eq!(heads.len(), 1);
        debug_assert_eq!(heads[0], input.head_ref);
        Ok(())
    } else {
        Err(KernelError::invalid(format!(
            "checkpoint head {} is not the current chain head for {:?}: current heads {:?}",
            input.head_ref, input.chain, heads
        )))
    }
}

/// A stored checkpoint answers a freshness query only for its own chain and expected head.
pub fn validate_checkpoint_claims(
    checkpoint: &ChainCheckpoint,
    chain: &ChainScope,
    expected_head: Option<&str>,
) -> Result<()> {
    if &checkpoint.chain != chain {
        return Err(KernelError::invalid(format!(
            "checkpoint {} belongs to {:?}, expected {:?}",
            checkpoint.checkpoint_ref, checkpoint.chain, chain
        )));
    }
    if let Some(expected_head) = expected_head
        && checkpoint.head_ref != expected_head
    {
        return Err(KernelError::invalid(format!(
            "checkpoint head {} does not match expected head {expected_head}",
            checkpoint.head_ref
        )));
    }
    Ok(())
}

/// A checkpoint is fresh while its head is still the chain's only head.
pub fn validate_checkpoint_is_head(index: &ChainIndex, checkpoint: &ChainCheckpoint, chain: &ChainScope) -> Result<()> {
    let heads = index.heads_for_chain(chain);
    if heads != [checkpoint.head_ref.clone()] {
        return Err(KernelError::invalid(format!(
            "checkpoint {} is stale: checkpoint head {}, current heads {:?}",
            checkpoint.checkpoint_ref, checkpoint.head_ref, heads
        )));
    }
    Ok(())
}

fn require_chain_link(
    index: &ChainIndex,
    chain: &ChainScope,
    link_ref: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    let Some(link) = index.links_by_ref.get(link_ref) else {
        return Err(KernelError::invalid(format!("{} {link_ref} is unavailable in ledger", label.as_str())));
    };
    if &link.chain != chain {
        return Err(KernelError::invalid(format!(
            "{} {link_ref} belongs to {:?}, expected {:?}",
            label.as_str(),
            link.chain,
            chain
        )));
    }
    Ok(())
}

fn validate_checkpoint_prior(index: &ChainIndex, input: &ChainCheckpointInput) -> Result<()> {
    let Some(prior_checkpoint_ref) = input.prior_checkpoint_ref.as_deref() else {
        let existing = index.checkpoints_for_chain(&input.chain);
        if existing.is_empty() {
            return Ok(());
        }
        return Err(KernelError::invalid(format!(
            "checkpoint prior checkpoint is required for {:?}; existing checkpoints {:?}",
            input.chain, existing
        )));
    };
    let prior = index.checkpoints_by_ref.get(prior_checkpoint_ref).ok_or_else(|| {
        KernelError::invalid(format!("prior checkpoint {prior_checkpoint_ref} is unavailable in ledger"))
    })?;
    if prior.chain != input.chain {
        return Err(KernelError::invalid(format!(
            "prior checkpoint {prior_checkpoint_ref} belongs to {:?}, expected {:?}",
            prior.chain, input.chain
        )));
    }
    let has_successor = index.checkpoints_by_ref.values().any(|checkpoint| {
        checkpoint.chain == input.chain && checkpoint.prior_checkpoint_ref.as_deref() == Some(prior_checkpoint_ref)
    });
    if has_successor {
        return Err(KernelError::invalid(format!(
            "prior checkpoint {prior_checkpoint_ref} already has an accepted successor"
        )));
    }
    debug_assert_eq!(prior.chain, input.chain);
    debug_assert!(!has_successor);
    ensure_link_descends_from(index, &input.chain, DescentPair {
        descendant_ref: &input.head_ref,
        ancestor_ref: &prior.head_ref,
    })
}

struct DescentPair<'a> {
    descendant_ref: &'a str,
    ancestor_ref: &'a str,
}

fn ensure_link_descends_from(index: &ChainIndex, chain: &ChainScope, pair: DescentPair<'_>) -> Result<()> {
    let (descendant_ref, ancestor_ref) = (pair.descendant_ref, pair.ancestor_ref);
    let ancestor = index.links_by_ref.get(ancestor_ref).ok_or_else(|| {
        KernelError::invalid(format!("prior checkpoint head {ancestor_ref} is unavailable in ledger"))
    })?;
    if &ancestor.chain != chain {
        return Err(KernelError::invalid(format!(
            "prior checkpoint head {ancestor_ref} belongs to {:?}, expected {:?}",
            ancestor.chain, chain
        )));
    }
    if descendant_ref == ancestor_ref {
        return Ok(());
    }
    debug_assert_eq!(&ancestor.chain, chain);
    debug_assert_ne!(descendant_ref, ancestor_ref);
    let mut current_ref = descendant_ref.to_owned();
    let mut seen = alloc::collections::BTreeSet::new();
    for _ in 0..=index.links_by_ref.len() {
        if !seen.insert(current_ref.clone()) {
            return Err(KernelError::invalid(format!(
                "checkpoint descent from {descendant_ref} to {ancestor_ref} encountered a cycle at {current_ref}"
            )));
        }
        let current = index.links_by_ref.get(&current_ref).ok_or_else(|| {
            KernelError::invalid(format!("checkpoint head walk reached unavailable link {current_ref}"))
        })?;
        if &current.chain != chain {
            return Err(KernelError::invalid(format!(
                "checkpoint head walk crossed into {:?}, expected {:?}",
                current.chain, chain
            )));
        }
        let Some(previous_ref) = current.previous_link_ref.as_ref() else {
            break;
        };
        if previous_ref == ancestor_ref {
            return Ok(());
        }
        current_ref.clone_from(previous_ref);
    }
    Err(KernelError::invalid(format!(
        "checkpoint head {descendant_ref} does not descend from prior checkpoint head {ancestor_ref}"
    )))
}
