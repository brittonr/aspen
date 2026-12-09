//! Scoped hash-chain evidence continuity.
//!
//! Chain links are local evidence-continuity records. They are deliberately scoped by
//! `(scope, id, epoch)` and do not provide a global actor-message order, fork-choice protocol,
//! cryptocurrency ledger, or ambient authority. A link's identity is only the BLAKE3 hash of its
//! canonical Preserves bytes; linking names payload refs without rewriting the payloads.
//!
//! The walkers read and append through [`store::ChainArtifactStore`]; a store failure keeps its own
//! type in [`store::ChainError::Store`].

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod admission;
pub(crate) mod codec;
mod inspection;
mod model;
mod port;

compat_module!(store, port);

pub use admission::admit::accept_chain_checkpoint;
pub use admission::admit::append_chain_link;
pub use admission::admit::publish_chain_anchor;
pub use admission::admit::validate_chain_checkpoint_freshness;
pub use admission::rules::validate_append;
pub use admission::rules::validate_genesis;
pub use codec::decode::parse_chain_anchor;
pub use codec::decode::parse_chain_checkpoint;
pub use codec::decode::parse_chain_fork_evidence;
pub use codec::decode::parse_chain_link;
pub use codec::decode::parse_chain_predicate_receipt;
pub use codec::encode::chain_anchor_value;
pub use codec::encode::chain_append_receipt_value;
pub use codec::encode::chain_checkpoint_value;
pub use codec::encode::chain_fork_evidence_value;
pub use codec::encode::chain_link_ref;
pub use codec::encode::chain_link_value;
pub use codec::encode::chain_predicate_receipt_value;
pub use codec::encode::chain_verify_receipt_value;
pub use codec::encode::chain_verify_receipt_value_with_policy;
pub use inspection::audit::build_chain_index;
pub use inspection::audit::verify_chain_segment;
pub use inspection::audit::verify_chain_segment_with_policy;
pub use model::artifacts::ChainAnchor;
pub use model::artifacts::ChainCheckpoint;
pub use model::artifacts::ChainCheckpointInput;
pub use model::artifacts::ChainForkEvidence;
pub use model::artifacts::ChainForkEvidenceValueInput;
pub use model::artifacts::ChainPredicateReceipt;
pub use model::artifacts::ChainPredicateReceiptValueInput;
pub use model::artifacts::ChainVerifyReceiptPolicyValueInput;
pub use model::artifacts::ChainVerifyReceiptValueInput;
pub use model::catalog::ChainIndex;
pub use model::outcome::ChainAppend;
pub use model::outcome::ChainVerify;
pub use model::terms::ChainCheck;
pub use model::terms::ChainContextRef;
pub use model::terms::ChainDiagnostic;
pub use model::terms::ChainForkPolicy;
pub use model::terms::ChainLink;
pub use model::terms::ChainLinkInput;
pub use model::terms::ChainPayload;
pub use model::terms::ChainProducer;
pub use model::terms::ChainScope;
pub use model::terms::ChainTrellisEvidence;
pub use model::terms::append_checks;
pub use model::terms::genesis_checks;
use port::*;

use crate::error::*;

pub const GENESIS_VALID_PREDICATE: &str = "molten.chain.genesis_valid.v1";
pub const APPEND_VALID_PREDICATE: &str = "molten.chain.append_valid.v1";
pub const SEGMENT_NO_GAP_PREDICATE: &str = "molten.chain.segment_no_gap.v1";
pub const SEGMENT_NO_FORK_PREDICATE: &str = "molten.chain.segment_no_fork.v1";
pub const DESCENDS_FROM_ANCHOR_PREDICATE: &str = "molten.chain.descends_from_anchor.v1";
pub const CHECKPOINT_COVERS_RANGE_PREDICATE: &str = "molten.chain.checkpoint_covers_range.v1";
pub const CHAIN_EVIDENCE_PURPOSE: &str = "chain-evidence";
/// Checkpoint control-plane mode: the checkpoint is accepted into the local ledger, not through a
/// replicated Raft command. v1 checkpoints named this `trellis-raft`, which no code path
/// implemented.
pub const CHECKPOINT_CONTROL_PLANE_MODE: &str = "local-checkpoint";
/// The most links one verification walks.
pub const MAX_EVIDENCE_CHAIN_LINKS: usize = 100_000;

const _: () = assert!(MAX_EVIDENCE_CHAIN_LINKS <= 1_000_000);

/// Signs a chain receipt for the [`CHAIN_EVIDENCE_PURPOSE`].
pub fn sign_chain_receipt(
    receipt: &molten_preserves_core::model::PackedValue,
    signer: &str,
    trust_root: &str,
    key: &str,
    parents: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    crate::signed::sign_receipt(&crate::signed::SignReceiptInput {
        receipt,
        signer,
        purpose: CHAIN_EVIDENCE_PURPOSE,
        trust_root,
        key,
        parents,
    })
}

/// Verifies a signed chain receipt for the [`CHAIN_EVIDENCE_PURPOSE`].
pub fn verify_signed_chain_receipt(
    value: &molten_preserves_core::model::PackedValue,
    trust_root: &str,
    key: &str,
) -> Result<crate::signed::SignedReceipt> {
    crate::signed::verify_signed_receipt(value, CHAIN_EVIDENCE_PURPOSE, trust_root, key)
}

/// The payload binding of a signed receipt stored under `signed_receipt_ref`.
pub fn signed_receipt_payload(signed_receipt_ref: impl Into<String>) -> ChainPayload {
    ChainPayload::new(
        "signed-receipt",
        signed_receipt_ref.into(),
        molten_preserves_core::schema::EVIDENCE_SIGNED_RECEIPT_SCHEMA,
    )
}

#[cfg(test)]
mod tests;
