//! Pure `#![no_std]` `2-of-4` hardware/physical threshold root custody, ephemeral hardware-attested
//! capability lease validation (`<= 15m` TTL), and FROST quorum-receipt verification contracts.
//!
//! # Honest Cryptographic Scope & Non-Claims
//! - Cluster KEK `2-of-4` splitting and reconstruction execute natively via
//!   [`crate::threshold::split_kek`] and [`crate::threshold::combine_cluster_kek`] (GF(256) Shamir
//!   with injected entropy, BLAKE3 commitments, and `ZeroizeOnDrop`).
//! - Hardware attestation verification MUST pass through [`HardwareAttestationVerifierPort`] to
//!   construct the non-deserializable [`VerifiedHardwareAttestation`] witness. Raw untrusted
//!   [`HardwareAttestationEvidence`] carries zero self-asserted verification booleans, and
//!   [`UnwiredHardwareAttestationVerifier`] denies fail-closed until Wave 2 hardware adapters are
//!   bound.
//! - `Cargo.lock` contains no third-party Schnorr/FROST elliptic-curve crate (`0` new crates
//!   mandated). FROST partial/aggregated signature verification sits behind
//!   [`FrostSignatureVerifierPort`] with explicit [`FrostCryptoNonClaim`] declarations.

mod council;
mod enclave;
mod shares;
mod types;

pub use council::FrostPartialSignatureSubmission;
pub use council::FrostQuorumVerifierPorts;
pub use council::FrostRootActionKind;
pub use council::FrostRootQuorumReceipt;
pub use council::FrostRootQuorumRequest;
pub use council::FrostSignatureVerifierPort;
pub use council::verify_frost_root_quorum;
pub use enclave::EphemeralVaultLeaseRequest;
pub use enclave::HardwareAttestationEvidence;
pub use enclave::HardwareAttestationVerifierPort;
pub use enclave::UnwiredHardwareAttestationVerifier;
pub use enclave::VerifiedHardwareAttestation;
pub use enclave::validate_ephemeral_vault_lease_request;
pub use enclave::verify_hardware_attestation;
pub use shares::reconstruct_root_kek_two_of_four;
pub use shares::split_root_kek_two_of_four;
pub use types::CustodyDomainSlot;
pub use types::DomainAssignedKekShare;
pub use types::DomainThresholdKekReceipt;
pub use types::FROST_CRYPTO_NON_CLAIMS;
pub use types::FrostCryptoNonClaim;
pub use types::HardwareAttestationRootKind;
pub use types::RootCustodyDomainPolicy;
pub use types::SecondaryApproverEnrollment;

/// Required quorum threshold `k` for root custody (`2-of-4`).
pub const ROOT_CUSTODY_THRESHOLD_K: u8 = 2;
/// Total primary hardware/physical root custody slots (`2-of-4`).
pub const ROOT_CUSTODY_TOTAL_N: u8 = 4;
/// Hard upper bound on production ephemeral Aspen Capability lease TTL in seconds (`15m`).
pub const MAX_EPHEMERAL_LEASE_TTL_SECS: u64 = 900;
/// Hard upper bound on production ephemeral Aspen Capability lease TTL in milliseconds (`15m`).
pub const MAX_EPHEMERAL_LEASE_TTL_MS: u64 = 900_000;
/// Maximum allowed hardware-attestation freshness skew in milliseconds (5 minutes).
pub const MAX_ATTESTATION_AGE_MS: u64 = 300_000;
/// Maximum byte length of raw hardware attestation evidence payload.
pub const MAX_ATTESTATION_PAYLOAD_BYTES: u64 = 16_384;
/// Maximum number of optional secondary approvers enrolled alongside the 4 primary slots.
pub const MAX_SECONDARY_APPROVERS: u64 = 8;
/// Canonical schema tag for [`FrostRootQuorumReceipt`].
pub const FROST_ROOT_QUORUM_RECEIPT_SCHEMA: &str = "aspen.vault.frost-root-quorum-receipt.v1";
/// Canonical schema tag for [`DomainThresholdKekReceipt`].
pub const DOMAIN_THRESHOLD_KEK_RECEIPT_SCHEMA: &str = "aspen.vault.domain-threshold-kek-receipt.v1";

pub(super) const FROST_QUORUM_RECEIPT_DOMAIN: &[u8] = b"aspen.vault.frost-root-quorum-receipt.v1\0";
pub(super) const DOMAIN_KEK_RECEIPT_DOMAIN: &[u8] = b"aspen.vault.domain-threshold-kek-receipt.v1\0";
pub(super) const ATTESTATION_WITNESS_DOMAIN: &[u8] = b"aspen.vault.verified-hw-attestation.v1\0";
