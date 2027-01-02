//! Canonical `#![no_std]` Preserves boundary receipts for Continuity retraction and denial events.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub const CONTINUITY_RETRACTION_RECEIPT_SCHEMA: &str = "onix.mesh.continuity.retraction-receipt.v1";
pub const CONTINUITY_DENIAL_RECEIPT_SCHEMA: &str = "onix.mesh.continuity.denial-receipt.v1";

/// Deterministic trigger that caused lease-bound convergent retraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ContinuityRetractionTrigger {
    OwnerDisconnect,
    GenerationRotation,
    AuthorityLoss,
    LeaseExpiry,
}

impl ContinuityRetractionTrigger {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OwnerDisconnect => "owner-disconnect",
            Self::GenerationRotation => "generation-rotation",
            Self::AuthorityLoss => "authority-loss",
            Self::LeaseExpiry => "lease-expiry",
        }
    }
}

/// Canonical Preserves boundary receipt emitted whenever lease-bound convergent retraction runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityRetractionReceipt {
    pub receipt_ref: String,
    pub namespace_id: String,
    pub origin_node: String,
    pub owner_session: String,
    pub trigger: ContinuityRetractionTrigger,
    pub fenced_generation: u64,
    pub fenced_lease_epoch: u64,
    pub retracted_assertion_refs: Vec<String>,
    pub post_retraction_state_hash: String,
    pub value: molten_preserves_core::model::PackedValue,
}

/// Canonical Preserves denial receipt emitted for cross-namespace, undeclared-schema,
/// noncanonical-payload, revoked-capability, or stale-generation assertion denials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityDenialReceipt {
    pub receipt_ref: String,
    pub namespace_id: String,
    pub origin_node: String,
    pub reason_code: &'static str,
    pub detail: String,
    pub value: molten_preserves_core::model::PackedValue,
}

pub(super) struct RetractionReceiptInput<'a> {
    pub namespace_id: &'a str,
    pub origin_node: &'a str,
    pub owner_session: &'a str,
    pub trigger: ContinuityRetractionTrigger,
    pub fenced_generation: u64,
    pub fenced_lease_epoch: u64,
    pub retracted_assertion_refs: Vec<String>,
    pub post_retraction_state_hash: String,
}

pub(super) fn build_retraction_receipt(mut input: RetractionReceiptInput<'_>) -> ContinuityRetractionReceipt {
    input.retracted_assertion_refs.sort();
    input.retracted_assertion_refs.dedup();
    let retracted_values = input.retracted_assertion_refs.iter().map(molten_preserves_core::build::string).collect();
    let value = molten_preserves_core::build::record("continuity-retraction-receipt-v1", vec![
        molten_preserves_core::build::string(CONTINUITY_RETRACTION_RECEIPT_SCHEMA),
        field("namespace-id", molten_preserves_core::build::string(input.namespace_id)),
        field("origin-node", molten_preserves_core::build::string(input.origin_node)),
        field("owner-session", molten_preserves_core::build::string(input.owner_session)),
        field("trigger", molten_preserves_core::build::string(input.trigger.as_str())),
        field("fenced-generation", molten_preserves_core::build::u64_value(input.fenced_generation)),
        field("fenced-lease-epoch", molten_preserves_core::build::u64_value(input.fenced_lease_epoch)),
        field("retracted-assertion-refs", molten_preserves_core::build::sequence(retracted_values)),
        field(
            "post-retraction-state-hash",
            molten_preserves_core::build::string(&input.post_retraction_state_hash),
        ),
    ]);
    let receipt_ref = molten_preserves_core::identity::ContentRef::of_value(&value).into_string();
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!input.post_retraction_state_hash.is_empty());
    ContinuityRetractionReceipt {
        receipt_ref,
        namespace_id: input.namespace_id.to_string(),
        origin_node: input.origin_node.to_string(),
        owner_session: input.owner_session.to_string(),
        trigger: input.trigger,
        fenced_generation: input.fenced_generation,
        fenced_lease_epoch: input.fenced_lease_epoch,
        retracted_assertion_refs: input.retracted_assertion_refs,
        post_retraction_state_hash: input.post_retraction_state_hash,
        value,
    }
}

pub(super) struct DenialReceiptInput<'a> {
    pub(super) namespace_id: &'a str,
    pub(super) origin_node: &'a str,
    pub(super) reason_code: &'static str,
    pub(super) detail: String,
}

pub(super) fn build_denial_receipt(input: DenialReceiptInput<'_>) -> ContinuityDenialReceipt {
    let value = molten_preserves_core::build::record("continuity-denial-receipt-v1", vec![
        molten_preserves_core::build::string(CONTINUITY_DENIAL_RECEIPT_SCHEMA),
        field("namespace-id", molten_preserves_core::build::string(input.namespace_id)),
        field("origin-node", molten_preserves_core::build::string(input.origin_node)),
        field("reason", molten_preserves_core::build::string(input.reason_code)),
        field("detail", molten_preserves_core::build::string(&input.detail)),
    ]);
    let receipt_ref = molten_preserves_core::identity::ContentRef::of_value(&value).into_string();
    ContinuityDenialReceipt {
        receipt_ref,
        namespace_id: input.namespace_id.to_string(),
        origin_node: input.origin_node.to_string(),
        reason_code: input.reason_code,
        detail: input.detail,
        value,
    }
}

fn field(
    label: &'static str,
    value: molten_preserves_core::model::PackedValue,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![value])
}
