use super::*;

pub(super) fn receipts(
    refs: &[String],
    artifacts: &OrderedMap<String, &ChainBundleArtifact>,
) -> Result<Vec<ParsedChainVerifyReceipt>> {
    refs.iter()
        .map(|verify_ref| {
            let artifact = artifacts
                .get(verify_ref)
                .ok_or_else(|| Failure::invalid_harness(format!("chain bundle missing verify receipt {verify_ref}")))?;
            parse_chain_verify_receipt_value(&artifact.value)
        })
        .collect()
}

pub(super) fn primary(receipts: &[ParsedChainVerifyReceipt]) -> Result<&ParsedChainVerifyReceipt> {
    receipts
        .first()
        .ok_or_else(|| Failure::invalid_harness("chain bundle must contain a verify receipt"))
}

pub(super) fn check_primary(input: PrimaryCheck<'_>) -> Result<()> {
    let primary = input.primary;
    if primary.decision != "pass" {
        return Err(Failure::invalid_harness(format!(
            "chain bundle verify receipt decision must be pass, got {}",
            primary.decision
        )));
    }
    if &primary.chain != input.chain
        || primary.anchor_ref.as_deref() != input.anchor_ref
        || primary.expected_head.as_deref() != input.head_ref
    {
        return Err(Failure::invalid_harness("chain bundle verify receipt does not match requested chain range"));
    }
    let has_fork_diagnostics = primary
        .diagnostics
        .iter()
        .any(|diagnostic| matches!(diagnostic.as_str(), "fork" | "sequence-conflict"));
    if has_fork_diagnostics && input.fork_policy == crate::lineage::ChainForkPolicy::RejectUnexpectedForks {
        return Err(Failure::invalid_harness("chain bundle contains fork diagnostics rejected by production policy"));
    }
    if has_fork_diagnostics && !input.has_forks {
        return Err(Failure::invalid_harness("chain bundle fork diagnostics require fork evidence artifacts"));
    }
    debug_assert_eq!(primary.decision, "pass");
    debug_assert_eq!(&primary.chain, input.chain);
    Ok(())
}

pub(super) fn payloads(
    verify: &ParsedChainVerifyReceipt,
    artifacts: &OrderedMap<String, &ChainBundleArtifact>,
) -> Result<()> {
    for payload_ref in &verify.payload_refs {
        if !artifacts.contains_key(payload_ref) {
            return Err(Failure::invalid_harness(format!(
                "chain bundle missing payload artifact {payload_ref} named by verify receipt"
            )));
        }
    }
    Ok(())
}

pub(super) fn predicates(
    verify: &ParsedChainVerifyReceipt,
    predicates: &OrderedMap<String, crate::lineage::ChainPredicateReceipt>,
) -> Result<()> {
    for predicate_ref in &verify.predicate_refs {
        let Some(predicate) = predicates.get(predicate_ref) else {
            return Err(Failure::invalid_harness(format!(
                "chain bundle missing predicate receipt {predicate_ref} named by verify receipt"
            )));
        };
        if predicate.decision == "fail" {
            return Err(Failure::invalid_harness(format!(
                "chain bundle predicate receipt {predicate_ref} has failing decision"
            )));
        }
    }
    Ok(())
}

pub(super) fn checkpoints(
    refs: &[String],
    artifacts: &OrderedMap<String, &ChainBundleArtifact>,
) -> Result<Vec<crate::lineage::ChainCheckpoint>> {
    refs.iter()
        .map(|checkpoint_ref| {
            let artifact = artifacts
                .get(checkpoint_ref)
                .ok_or_else(|| Failure::invalid_harness(format!("chain bundle missing checkpoint {checkpoint_ref}")))?;
            crate::lineage::parse_chain_checkpoint(&artifact.value)
        })
        .collect()
}

pub(super) fn validate_chain_links(
    links: &OrderedMap<String, crate::lineage::ChainLink>,
    verify: &ParsedChainVerifyReceipt,
    anchor_ref: Option<&str>,
    head_ref: Option<&str>,
) -> Result<()> {
    if verify.verified_links.is_empty() {
        return Err(Failure::invalid_harness("chain bundle verify receipt contains no verified links"));
    }
    if let Some(anchor_ref) = anchor_ref
        && verify.verified_links.first().map(String::as_str) != Some(anchor_ref)
    {
        return Err(Failure::invalid_harness("chain bundle segment does not begin at requested anchor"));
    }
    if let Some(head_ref) = head_ref
        && verify.verified_links.last().map(String::as_str) != Some(head_ref)
    {
        return Err(Failure::invalid_harness("chain bundle segment does not end at requested head"));
    }
    for (position, link_ref) in verify.verified_links.iter().enumerate() {
        let link = links
            .get(link_ref)
            .ok_or_else(|| Failure::invalid_harness(format!("chain bundle missing verified link {link_ref}")))?;
        if link.chain != verify.chain {
            return Err(Failure::invalid_harness("chain bundle link belongs to a different chain scope"));
        }
        if position == 0 && anchor_ref.is_none() {
            crate::lineage::validate_genesis(link)?;
        }
        if position > 0 {
            let previous_ref = &verify.verified_links[position.saturating_sub(1)];
            let previous = links.get(previous_ref).ok_or_else(|| {
                Failure::invalid_harness(format!("chain bundle missing previous link {previous_ref}"))
            })?;
            crate::lineage::validate_append(previous, link)?;
        }
    }
    debug_assert!(!verify.verified_links.is_empty());
    debug_assert!(verify.verified_links.iter().all(|link_ref| links.contains_key(link_ref)));
    Ok(())
}

pub(super) fn validate_bundle_checkpoints(
    chain: &crate::lineage::ChainScope,
    checkpoints: &[crate::lineage::ChainCheckpoint],
    artifacts: &OrderedMap<String, &ChainBundleArtifact>,
    links: &OrderedMap<String, crate::lineage::ChainLink>,
    predicates: &OrderedMap<String, crate::lineage::ChainPredicateReceipt>,
) -> Result<()> {
    for checkpoint in checkpoints {
        if &checkpoint.chain != chain {
            return Err(Failure::invalid_harness("chain bundle checkpoint belongs to a different chain"));
        }
        if !links.contains_key(&checkpoint.anchor_link_ref) || !links.contains_key(&checkpoint.head_ref) {
            return Err(Failure::invalid_harness("chain bundle checkpoint anchor/head links are unavailable"));
        }
        let Some(verify_artifact) = artifacts.get(&checkpoint.verify_receipt_ref) else {
            return Err(Failure::invalid_harness("chain bundle checkpoint verify receipt is unavailable"));
        };
        let verify = parse_chain_verify_receipt_value(&verify_artifact.value)?;
        if verify.decision != "pass"
            || verify.anchor_ref.as_deref() != Some(&checkpoint.anchor_link_ref)
            || verify.expected_head.as_deref() != Some(&checkpoint.head_ref)
        {
            return Err(Failure::invalid_harness(
                "chain bundle checkpoint verify receipt does not bind checkpoint range",
            ));
        }
        let Some(predicate) = predicates.get(&checkpoint.range_predicate_ref) else {
            return Err(Failure::invalid_harness("chain bundle checkpoint range predicate is unavailable"));
        };
        if predicate.predicate != crate::lineage::CHECKPOINT_COVERS_RANGE_PREDICATE || predicate.decision != "pass" {
            return Err(Failure::invalid_harness(
                "chain bundle checkpoint range predicate must be a passing checkpoint coverage receipt",
            ));
        }
    }
    debug_assert!(checkpoints.iter().all(|checkpoint| &checkpoint.chain == chain));
    debug_assert!(checkpoints.iter().all(|checkpoint| predicates.contains_key(&checkpoint.range_predicate_ref)));
    Ok(())
}
