//! Scoped hash-chain evidence continuity.
//!
//! Chain links are local evidence-continuity records. They are deliberately scoped by
//! `(scope, id, epoch)` and do not provide a global actor-message order, fork-choice protocol,
//! cryptocurrency ledger, or ambient authority. A link's identity is only the BLAKE3 hash of its
//! canonical Preserves bytes; linking names payload refs without rewriting the payloads.

pub mod append;
pub mod artifacts;
pub mod checkpoint;
pub mod diagnose;
pub mod index;
pub mod model;
pub mod store;
pub mod validate;

pub use artifacts::ChainAnchor;
pub use artifacts::ChainCheckpoint;
pub use artifacts::ChainCheckpointInput;
pub use artifacts::ChainForkEvidence;
pub use artifacts::ChainForkEvidenceValueInput;
pub use artifacts::ChainPredicateReceipt;
pub use artifacts::ChainPredicateReceiptValueInput;
pub use artifacts::ChainVerifyReceiptPolicyValueInput;
pub use artifacts::ChainVerifyReceiptValueInput;
pub use index::ChainIndex;
pub use model::ChainCheck;
pub use model::ChainContextRef;
pub use model::ChainDiagnostic;
pub use model::ChainForkPolicy;
pub use model::ChainLink;
pub use model::ChainLinkInput;
pub use model::ChainPayload;
pub use model::ChainProducer;
pub use model::ChainScope;
pub use model::ChainTrellisEvidence;
pub use model::append_checks;
pub use model::genesis_checks;
pub use validate::validate_append;
pub use validate::validate_genesis;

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

#[cfg(test)]
mod tests;
