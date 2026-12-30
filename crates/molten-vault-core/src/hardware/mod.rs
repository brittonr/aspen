//! Silicon-to-Commit hardware-rooted UKI + GF(256) Shamir `k`-of-`n` KEK unseal binding for
//! Mantle Ed25519 quorum, Noble LMS/HSS, and Lattice UCAN signing keys.
//!
//! Pure `#![no_std]` functional core:
//! 1. Verifies `measured_uki_blake3` against an [`crate::uki_attest::ApprovedUkiPolicy`] (matching
//!    OnixOS `UkiGeneration.uki_blake3`). Missing, malformed, unenrolled, or unapproved UKI hashes
//!    fail closed with [`UkiThresholdStatus::UnapprovedUkiRejected`].
//! 2. Reconstructs the 32-byte Cluster KEK via [`crate::threshold::combine_cluster_kek`] over
//!    GF(256). Fewer than `k` valid Shamir shares, duplicate indices, or commitment mismatches fail
//!    closed with [`UkiThresholdStatus::InsufficientThresholdShares`].
//! 3. Unseals envelope-encrypted Mantle Ed25519 quorum, Noble LMS/HSS, and Lattice UCAN signer key
//!    envelopes via [`crate::crypto::open_secret`], verifies each signer's BLAKE3 key commitment,
//!    and emits a canonical [`SiliconToCommitReceipt`] carrying
//!    `UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED` with zero plaintext retention.

mod flow;
mod proof;
#[cfg(test)]
mod tests;
mod verdict;
mod wrapping;

pub use self::flow::unseal_silicon_to_commit_signers;
pub use self::proof::SignerBindingReceipt;
pub use self::proof::SiliconToCommitReceipt;
pub use self::proof::verify_silicon_to_commit_receipt;
pub use self::verdict::SiliconToCommitFailure;
pub use self::verdict::SiliconToCommitUnsealOutcome;
pub use self::verdict::SiliconToCommitUnsealRequest;
pub use self::verdict::UkiThresholdStatus;
pub use self::verdict::UnsealedSignerKey;
pub use self::wrapping::BoundSignerEnvelope;
pub use self::wrapping::SealBoundSignerInput;
pub use self::wrapping::SignerSuite;
pub use self::wrapping::compute_signer_key_commitment_hex;
pub use self::wrapping::seal_bound_signer;

/// Canonical schema identifier for [`SiliconToCommitReceipt`].
pub const SILICON_TO_COMMIT_RECEIPT_SCHEMA: &str = "aspen.silicon-to-commit-unseal.v1";

/// Environment / verdict key emitted by Wave 9 UKI + threshold unseal gates.
pub const UKI_THRESHOLD_STATUS_ENV_KEY: &str = "UKI_THRESHOLD_STATUS";

/// Canonical passing status line required by Kiln and Wave 9 Lattice DAG gates.
pub const UKI_THRESHOLD_STATUS_UNSEALED_ATTESTED: &str = "UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED";

/// Domain-separation prefix for bound signer key commitments.
pub const SIGNER_KEY_COMMITMENT_DOMAIN: &[u8] = b"aspen-silicon-to-commit-signer-key-v1";

/// Domain-separation prefix for per-signer unseal binding digests.
pub const SIGNER_BINDING_DOMAIN: &[u8] = b"aspen-silicon-to-commit-signer-binding-v1";

/// Domain-separation prefix for [`SiliconToCommitReceipt`] digests.
pub const UNSEAL_RECEIPT_DOMAIN: &[u8] = b"aspen-silicon-to-commit-receipt-v1";

/// Maximum number of bound signer envelopes admitted in one unseal request.
pub const MAX_BOUND_SIGNERS: usize = 64;

/// Maximum byte length for UCAN DID / capability scope metadata fields.
pub const MAX_SIGNER_META_BYTES: usize = 256;
