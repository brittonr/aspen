//! Scoped hash-chain evidence continuity.
//!
//! Chain links are local evidence-continuity records. They are deliberately scoped by
//! `(scope, id, epoch)` and do not provide a global actor-message order, fork-choice protocol,
//! cryptocurrency ledger, or ambient authority. A link's identity is only the BLAKE3 hash of its
//! canonical Preserves bytes; linking names payload refs without rewriting the payloads.
//!
//! The walkers read and append through [`port::ChainArtifactStore`]; a store failure keeps its own
//! type in [`port::ChainError::Store`].

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod admission;
pub(crate) mod codec;
mod inspection;
mod model;
pub mod port;

mod exports {
    pub use super::admission::admit::*;
    pub use super::admission::rules::*;
    pub use super::codec::decode::*;
    pub use super::codec::encode::*;
    pub use super::inspection::audit::*;
    pub use super::model::artifacts::*;
    pub use super::model::catalog::*;
    pub use super::model::outcome::*;
    pub use super::model::terms::*;
}

mod constants {
    pub const GENESIS_VALID_PREDICATE: &str = "molten.chain.genesis_valid.v1";
    pub const APPEND_VALID_PREDICATE: &str = "molten.chain.append_valid.v1";
    pub const SEGMENT_NO_GAP_PREDICATE: &str = "molten.chain.segment_no_gap.v1";
    pub const SEGMENT_NO_FORK_PREDICATE: &str = "molten.chain.segment_no_fork.v1";
    pub const DESCENDS_FROM_ANCHOR_PREDICATE: &str = "molten.chain.descends_from_anchor.v1";
    pub const CHECKPOINT_COVERS_RANGE_PREDICATE: &str = "molten.chain.checkpoint_covers_range.v1";
    pub const CHAIN_EVIDENCE_PURPOSE: &str = "chain-evidence";
    /// Checkpoint control-plane mode: the checkpoint is accepted into the local ledger, not through
    /// a replicated Raft command. v1 checkpoints named this `trellis-raft`, which no code path
    /// implemented.
    pub const CHECKPOINT_CONTROL_PLANE_MODE: &str = "local-checkpoint";
    /// The most links one verification walks.
    pub const MAX_EVIDENCE_CHAIN_LINKS: usize = 100_000;
}

pub use constants::*;
pub use exports::*;
use port::*;

use crate::denial::*;

const _: () = assert!(MAX_EVIDENCE_CHAIN_LINKS <= 1_000_000);

/// Signer, trust root, key, and parent receipt refs for signing a chain receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignChainReceiptInput<'a> {
    pub signer: &'a str,
    pub trust_root: &'a str,
    pub key: &'a str,
    pub parents: &'a [String],
}

/// Trust root and verification key for checking a signed chain receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainReceiptVerificationKey<'a> {
    pub trust_root: &'a str,
    pub key: &'a str,
}

/// Signs a chain receipt for the [`CHAIN_EVIDENCE_PURPOSE`].
pub fn sign_chain_receipt(
    receipt: &molten_preserves_core::model::PackedValue,
    input: &SignChainReceiptInput<'_>,
) -> Result<molten_preserves_core::model::PackedValue> {
    crate::attestation::sign_receipt(&crate::attestation::SignReceiptInput {
        receipt,
        signer: input.signer,
        purpose: CHAIN_EVIDENCE_PURPOSE,
        trust_root: input.trust_root,
        key: input.key,
        parents: input.parents,
    })
}

/// Verifies a signed chain receipt for the [`CHAIN_EVIDENCE_PURPOSE`].
pub fn verify_signed_chain_receipt(
    value: &molten_preserves_core::model::PackedValue,
    verification: &ChainReceiptVerificationKey<'_>,
) -> Result<crate::attestation::SignedReceipt> {
    crate::attestation::verify_signed_receipt(value, &crate::attestation::ReceiptVerificationScope {
        required_purpose: CHAIN_EVIDENCE_PURPOSE,
        trust_root: verification.trust_root,
        key: verification.key,
    })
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
