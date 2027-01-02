//! Shape and transition validation of parsed chain artifacts.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::refs::*;

/// A genesis link: sequence 0, no previous link, a passing genesis predicate and checks.
pub fn validate_genesis(link: &ChainLink) -> Result<()> {
    validate_chain_link_shape(link)?;
    if link.sequence != 0 {
        return Err(KernelError::invalid(format!("genesis chain link sequence must be 0, got {}", link.sequence)));
    }
    if link.previous_link_ref.is_some() {
        return Err(KernelError::invalid("genesis chain link must not name a previous link"));
    }
    require_trellis_pass(link, GENESIS_VALID_PREDICATE)?;
    for name in [
        "genesis-sequence",
        "no-previous-link",
        "payload-ref-binding",
        "scoped-chain-not-global-order",
    ] {
        require_pass_check(link, name)?;
    }
    Ok(())
}

/// An append: same scope, bound to `previous`, sequence `previous + 1`, passing append checks.
pub fn validate_append(previous: &ChainLink, link: &ChainLink) -> Result<()> {
    validate_chain_link_shape(previous)?;
    validate_chain_link_shape(link)?;
    if previous.chain != link.chain {
        return Err(KernelError::invalid(format!(
            "append link must stay in the same chain scope/id/epoch: previous={:?} next={:?}",
            previous.chain, link.chain
        )));
    }
    let Some(previous_link_ref) = &link.previous_link_ref else {
        return Err(KernelError::invalid("append chain link must name a previous link"));
    };
    if previous_link_ref != &previous.link_ref {
        return Err(KernelError::invalid(format!(
            "append previous link ref mismatch: got {previous_link_ref}, expected {}",
            previous.link_ref
        )));
    }
    let expected_sequence = previous
        .sequence
        .checked_add(1)
        .ok_or_else(|| KernelError::invalid(format!("cannot append after max sequence {}", previous.sequence)))?;
    if link.sequence != expected_sequence {
        return Err(KernelError::invalid(format!(
            "append sequence must be previous + 1: got {}, expected {expected_sequence}",
            link.sequence
        )));
    }
    require_trellis_pass(link, APPEND_VALID_PREDICATE)?;
    for name in [
        "same-chain-scope",
        "previous-link-binding",
        "sequence-monotonicity",
        "payload-ref-binding",
    ] {
        require_pass_check(link, name)?;
    }
    debug_assert_eq!(previous.chain, link.chain);
    debug_assert_eq!(link.sequence, expected_sequence);
    Ok(())
}

pub fn validate_chain_scope(chain: &ChainScope) -> Result<()> {
    require_non_empty(&chain.scope, molten_preserves_core::view::FieldLabel("chain scope"))?;
    require_non_empty(&chain.id, molten_preserves_core::view::FieldLabel("chain id"))?;
    require_non_empty(&chain.epoch, molten_preserves_core::view::FieldLabel("chain epoch"))
}

pub fn validate_producer(producer: &ChainProducer) -> Result<()> {
    require_non_empty(&producer.id, molten_preserves_core::view::FieldLabel("producer id"))?;
    require_ref(&producer.key_ref, molten_preserves_core::view::FieldLabel("producer key ref"))
}

pub fn validate_chain_link_shape(link: &ChainLink) -> Result<()> {
    validate_chain_scope(&link.chain)?;
    require_ref(&link.link_ref, molten_preserves_core::view::FieldLabel("chain link ref"))?;
    if let Some(previous_link_ref) = &link.previous_link_ref {
        require_ref(previous_link_ref, molten_preserves_core::view::FieldLabel("previous link ref"))?;
    }
    require_non_empty(&link.payload.kind, molten_preserves_core::view::FieldLabel("payload kind"))?;
    require_ref(&link.payload.artifact_ref, molten_preserves_core::view::FieldLabel("payload ref"))?;
    require_non_empty(&link.payload.schema, molten_preserves_core::view::FieldLabel("payload schema"))?;
    for context_ref in &link.context_refs {
        require_non_empty(&context_ref.label, molten_preserves_core::view::FieldLabel("context ref label"))?;
        require_ref(&context_ref.artifact_ref, molten_preserves_core::view::FieldLabel("context artifact ref"))?;
    }
    require_non_empty(&link.producer.id, molten_preserves_core::view::FieldLabel("producer id"))?;
    require_ref(&link.producer.key_ref, molten_preserves_core::view::FieldLabel("producer key ref"))?;
    require_non_empty(&link.trellis.predicate, molten_preserves_core::view::FieldLabel("trellis predicate"))?;
    require_ref(&link.trellis.input_ref, molten_preserves_core::view::FieldLabel("trellis input ref"))?;
    require_non_empty(&link.trellis.decision, molten_preserves_core::view::FieldLabel("trellis decision"))?;
    debug_assert!(!link.link_ref.is_empty());
    debug_assert!(!link.payload.artifact_ref.is_empty());
    require_named_checks(&link.checks, CheckFieldLabels {
        name_field: "chain check name",
        decision_field: "chain check decision",
    })
}

pub fn validate_chain_predicate_receipt_shape(receipt: &ChainPredicateReceipt) -> Result<()> {
    require_ref(&receipt.receipt_ref, molten_preserves_core::view::FieldLabel("chain predicate receipt ref"))?;
    require_non_empty(&receipt.predicate, molten_preserves_core::view::FieldLabel("chain predicate name"))?;
    if !matches!(receipt.decision.as_str(), "pass" | "fail" | "retained") {
        return Err(KernelError::invalid(format!("unsupported chain predicate decision {}", receipt.decision)));
    }
    require_refs(&receipt.subject_refs, "chain predicate subject ref")?;
    require_refs(&receipt.input_refs, "chain predicate input ref")?;
    require_refs(&receipt.context_refs, "chain predicate context ref")?;
    require_pass_check_in(&receipt.checks, "trellis-bounded-predicate")
        .or_else(|_| require_pass_check_in(&receipt.checks, "segment-contiguity"))
        .or_else(|_| require_pass_check_in(&receipt.checks, "fork-policy-profile"))
        .or_else(|_| require_pass_check_in(&receipt.checks, "anchor-descent"))
        .or_else(|_| require_pass_check_in(&receipt.checks, "checkpoint-range-coverage"))
}

pub fn validate_chain_fork_record_shape(fork: &ChainForkRecord) -> Result<()> {
    require_ref(&fork.evidence_ref, molten_preserves_core::view::FieldLabel("chain fork evidence ref"))?;
    validate_chain_scope(&fork.chain)?;
    if let Some(parent_ref) = &fork.parent_ref {
        require_ref(parent_ref, molten_preserves_core::view::FieldLabel("fork parent ref"))?;
    }
    if fork.child_refs.len() < 2 {
        return Err(KernelError::invalid("fork evidence must name at least two child/head refs"));
    }
    require_refs(&fork.child_refs, "fork child ref")?;
    if let Some(selected_head) = &fork.selected_head {
        require_ref(selected_head, molten_preserves_core::view::FieldLabel("fork selected head ref"))?;
    }
    if !matches!(fork.profile.as_str(), "reject-unexpected-forks" | "retain-fork-evidence") {
        return Err(KernelError::invalid(format!("unsupported fork policy profile {}", fork.profile)));
    }
    if !matches!(fork.decision.as_str(), "reject" | "retain") {
        return Err(KernelError::invalid(format!("unsupported fork decision {}", fork.decision)));
    }
    debug_assert!(fork.child_refs.len() >= 2);
    debug_assert!(!fork.evidence_ref.is_empty());
    require_pass_check_in(&fork.checks, "fork-detected")?;
    require_pass_check_in(&fork.checks, "fork-policy-profile")?;
    require_pass_check_in(&fork.checks, "diagnostic-retention")
}

pub fn validate_chain_anchor_shape(anchor: &ChainAnchor) -> Result<()> {
    require_ref(&anchor.anchor_ref, molten_preserves_core::view::FieldLabel("chain anchor ref"))?;
    validate_chain_scope(&anchor.chain)?;
    require_ref(&anchor.link_ref, molten_preserves_core::view::FieldLabel("anchor link ref"))?;
    require_refs(&anchor.policy_refs, "anchor policy ref")?;
    validate_producer(&anchor.producer)?;
    require_pass_check_in(&anchor.checks, "trusted-anchor")?;
    require_pass_check_in(&anchor.checks, "anchor-link-available")
}

pub fn validate_chain_checkpoint_shape(checkpoint: &ChainCheckpoint) -> Result<()> {
    require_ref(&checkpoint.checkpoint_ref, molten_preserves_core::view::FieldLabel("chain checkpoint ref"))?;
    validate_chain_scope(&checkpoint.chain)?;
    if let Some(prior_checkpoint_ref) = &checkpoint.prior_checkpoint_ref {
        require_ref(prior_checkpoint_ref, molten_preserves_core::view::FieldLabel("prior checkpoint ref"))?;
    }
    require_ref(&checkpoint.anchor_link_ref, molten_preserves_core::view::FieldLabel("checkpoint anchor link ref"))?;
    require_ref(&checkpoint.head_ref, molten_preserves_core::view::FieldLabel("checkpoint head ref"))?;
    require_ref(
        &checkpoint.verify_receipt_ref,
        molten_preserves_core::view::FieldLabel("checkpoint verify receipt ref"),
    )?;
    require_ref(
        &checkpoint.range_predicate_ref,
        molten_preserves_core::view::FieldLabel("checkpoint range predicate ref"),
    )?;
    require_refs(&checkpoint.policy_refs, "checkpoint policy ref")?;
    require_refs(&checkpoint.membership_refs, "checkpoint membership ref")?;
    validate_producer(&checkpoint.producer)?;
    debug_assert!(!checkpoint.anchor_link_ref.is_empty());
    debug_assert!(!checkpoint.head_ref.is_empty());
    require_pass_check_in(&checkpoint.checks, "raft-control-plane-command")?;
    require_pass_check_in(&checkpoint.checks, "verified-range")?;
    require_pass_check_in(&checkpoint.checks, "checkpoint-freshness")
}

/// The checkpoint input's own fields, before it is bound to the chain index.
pub fn validate_checkpoint_input_refs(input: &ChainCheckpointInput) -> Result<()> {
    validate_chain_scope(&input.chain)?;
    require_ref(&input.anchor_link_ref, molten_preserves_core::view::FieldLabel("checkpoint anchor link ref"))?;
    require_ref(&input.head_ref, molten_preserves_core::view::FieldLabel("checkpoint head ref"))?;
    require_ref(&input.verify_receipt_ref, molten_preserves_core::view::FieldLabel("checkpoint verify receipt ref"))?;
    require_ref(
        &input.range_predicate_ref,
        molten_preserves_core::view::FieldLabel("checkpoint range predicate ref"),
    )
}

/// The checkpoint input's policy, membership, producer and check claims.
pub fn validate_checkpoint_input_claims(input: &ChainCheckpointInput) -> Result<()> {
    require_refs(&input.policy_refs, "checkpoint policy ref")?;
    require_refs(&input.membership_refs, "checkpoint membership ref")?;
    validate_producer(&input.producer)?;
    require_named_checks(&input.checks, CheckFieldLabels {
        name_field: "checkpoint check name",
        decision_field: "checkpoint check decision",
    })?;
    for name in ["raft-control-plane-command", "verified-range", "checkpoint-freshness"] {
        require_pass_check_in(&input.checks, name)
            .map_err(|_| KernelError::invalid(format!("chain checkpoint missing pass check {name}")))?;
    }
    Ok(())
}

fn require_trellis_pass(link: &ChainLink, expected_predicate: &str) -> Result<()> {
    if link.trellis.predicate != expected_predicate {
        return Err(KernelError::invalid(format!(
            "chain link trellis predicate {} does not match expected {expected_predicate}",
            link.trellis.predicate
        )));
    }
    if link.trellis.decision != "pass" {
        return Err(KernelError::invalid(format!(
            "chain link trellis decision must be pass, got {}",
            link.trellis.decision
        )));
    }
    Ok(())
}

fn require_pass_check(link: &ChainLink, name: &str) -> Result<()> {
    require_pass_check_in(&link.checks, name)
        .map_err(|_| KernelError::invalid(format!("chain link missing pass check {name}")))
}

fn require_pass_check_in(checks: &[ChainCheck], name: &str) -> Result<()> {
    if checks.iter().any(|check| check.name == name && check.decision == "pass") {
        Ok(())
    } else {
        Err(KernelError::invalid(format!("missing pass check {name}")))
    }
}

struct CheckFieldLabels<'a> {
    name_field: &'a str,
    decision_field: &'a str,
}

fn require_named_checks(checks: &[ChainCheck], labels: CheckFieldLabels<'_>) -> Result<()> {
    for check in checks {
        require_non_empty(&check.name, molten_preserves_core::view::FieldLabel(labels.name_field))?;
        require_non_empty(&check.decision, molten_preserves_core::view::FieldLabel(labels.decision_field))?;
    }
    Ok(())
}

fn require_refs(values: &[String], field: &str) -> Result<()> {
    values
        .iter()
        .try_for_each(|value| require_ref(value, molten_preserves_core::view::FieldLabel(field)))
}

/// A non-empty canonical content ref.
pub fn require_ref(value: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    require_non_empty(value, field)?;
    crate::refs::validate_content_ref(value).map_err(|error| {
        KernelError::invalid(format!(
            "unsupported {} {value}; expected canonical content ref: {}",
            field.as_str(),
            error.nested()
        ))
    })
}
