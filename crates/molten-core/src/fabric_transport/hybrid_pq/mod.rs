//! Pure `#![no_std]` hybrid post-quantum (`X25519 + ML-KEM-1024 + ML-DSA-87 + LMS/HSS`)
//! transport suite descriptors, `.npkg v3` bundle-admission validation, downgrade-refusal laws,
//! and domain-separated BLAKE3 session key derivation.
//!
//! # Honest Cryptographic Scope & Non-Claims
//! `molten-core` is a `#![no_std]` pure descriptor/validation kernel with zero external PQ
//! algorithm crates in `Cargo.lock`. This module enforces exact suite negotiation, `.npkg v3`
//! `NoStdLeanKernel` (`NLD1`) admission metadata, `.unpkg` rejection, downgrade refusal, wire
//! parameter sizes, stateful `LMS/HSS` monotonic leaf-index non-rollback bounds, and real
//! domain-separated BLAKE3 session KDF (`aspen-mesh-hybrid-pq-v1`) over externally supplied
//! shared secrets. Native FIPS 203 (`ML-KEM-1024`), FIPS 204 (`ML-DSA-87`), and NIST SP 800-208
//! stateful `LMS/HSS` primitives MUST be supplied by an admitted fat `x86_64`+`aarch64`
//! `.npkg v3` crypto provider port — this crate never substitutes BLAKE3 stand-ins for PQ KEM
//! or signature verification.

#[path = "auth.rs"]
mod auth;
#[path = "kdf.rs"]
mod kdf;
#[path = "model.rs"]
mod model;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
#[path = "witness.rs"]
mod witness;

use alloc::string::ToString;

pub use auth::*;
pub use kdf::*;
pub use model::*;
pub use witness::*;

mod constants {
    /// Canonical hybrid PQ suite identifier for `IrohPeerMesh` (`molten/mesh-pool/2`).
    pub const HYBRID_PQ_SUITE_ID: &str = "molten.transport.hybrid-pq.x25519-mlkem1024-mldsa87-lmshss.v1";
    /// Domain-separation context for BLAKE3 hybrid session key derivation.
    pub const HYBRID_PQ_KDF_DOMAIN: &str = "aspen-mesh-hybrid-pq-v1";
    /// Canonical schema tag for [`HybridPqHandshakeReceipt`].
    pub const HYBRID_PQ_RECEIPT_SCHEMA: &str = "molten.transport.hybrid-pq-handshake-receipt.v1";
    /// Canonical schema tag for fat `x86_64`+`aarch64` `.npkg v3` proof-carrying bundles.
    pub const NPKG_V3_BUNDLE_SCHEMA: &str = "noble.npkg.v3";
    /// Required magic identifier for deterministic `NoStdLeanKernel` proof replay streams.
    pub const NPKG_V3_PROOF_MAGIC: &str = "NLD1";
    /// Required Lean 4.35 kernel release tag for `.npkg v3` proof admission.
    pub const NO_STD_LEAN_KERNEL_VERSION: &str = "lean-4.35";
    /// Target in-process `NLD1` proof replay latency budget in microseconds (~1.5 ms).
    pub const TARGET_NLD1_REPLAY_BUDGET_US: u64 = 1_500;
    /// Hard fail-closed ceiling for `NLD1` proof replay latency in microseconds (5 ms).
    pub const MAX_NLD1_REPLAY_BUDGET_US: u64 = 5_000;
    /// Required ALPN for hybrid PQ `IrohPeerMesh` sessions.
    pub const HYBRID_PQ_REQUIRED_ALPN: &str = "molten/mesh-pool/2";
}
mod wire_sizes {
    /// Exact X25519 key share and shared secret length in bytes.
    pub const X25519_KEY_SHARE_BYTES: u64 = 32;
    /// Exact FIPS 203 `ML-KEM-1024` encapsulation key length in bytes.
    pub const ML_KEM_1024_ENCAP_KEY_BYTES: u64 = 1_568;
    /// Exact FIPS 203 `ML-KEM-1024` ciphertext length in bytes.
    pub const ML_KEM_1024_CIPHERTEXT_BYTES: u64 = 1_568;
    /// Exact FIPS 204 `ML-DSA-87` public key length in bytes.
    pub const ML_DSA_87_PUBLIC_KEY_BYTES: u64 = 2_592;
    /// Exact FIPS 204 `ML-DSA-87` signature length in bytes.
    pub const ML_DSA_87_SIGNATURE_BYTES: u64 = 4_627;
    /// Minimum NIST SP 800-208 `LMS/HSS` signature length in bytes (L1/H5 SHA-256/N32 floor).
    pub const LMS_HSS_MIN_SIGNATURE_BYTES: u64 = 1_280;
    /// Maximum admitted `LMS/HSS` signature length in bytes.
    pub const LMS_HSS_MAX_SIGNATURE_BYTES: u64 = 16_384;
    /// Required proved algorithm names inside an admitted `.npkg v3` crypto bundle.
    pub const REQUIRED_NPKG_V3_ALGORITHMS: [&str; 3] = ["ml-kem-1024", "ml-dsa-87", "lms-hss"];
}

const HYBRID_PQ_RECEIPT_DOMAIN: &[u8] = b"molten.transport.hybrid-pq-handshake-receipt.v1\0";
const HYBRID_PQ_KDF_MATERIAL_DOMAIN: &[u8] = b"aspen-mesh-hybrid-pq-v1\0";
const HYBRID_PQ_TRANSCRIPT_DOMAIN: &[u8] = b"aspen-mesh-hybrid-pq-transcript-v1\0";
const HYBRID_PQ_INITIATOR_TX_CONTEXT: &str = "aspen-mesh-hybrid-pq-v1/initiator-to-responder";
const HYBRID_PQ_RESPONDER_TX_CONTEXT: &str = "aspen-mesh-hybrid-pq-v1/responder-to-initiator";

const DOWNGRADE_SUITE_MARKERS: [&str; 9] = [
    "classical",
    "x25519-only",
    "ed25519-only",
    "mlkem768",
    "ml-kem-768",
    "mlkem512",
    "ml-kem-512",
    "mldsa65",
    "ml-dsa-65",
];

/// Validate that `suite_id` equals [`HYBRID_PQ_SUITE_ID`], distinguishing classical/PQ downgrades
/// from unknown suite identifiers fail-closed.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn validate_hybrid_pq_suite_id(suite_id: &str) -> Result<(), HybridPqIssue> {
    if suite_id == HYBRID_PQ_SUITE_ID {
        return Ok(());
    }
    let lower = suite_id.to_ascii_lowercase();
    if DOWNGRADE_SUITE_MARKERS.iter().any(|marker| lower.contains(marker)) {
        return Err(HybridPqIssue::ClassicalOrDowngradeSuiteRejected);
    }
    Err(HybridPqIssue::UnknownSuiteRejected)
}

/// Validate a hybrid PQ handshake offer against a non-constructible [`VerifiedNpkgV3Bundle`].
///
/// Refuses classical-only / `ml-kem-768` downgrades, malformed key/ciphertext/signature lengths,
/// mismatched [`VerifiedHybridPqSignatures`] bindings, stateful `LMS/HSS` leaf rollback or
/// exhaustion, and transcript/bundle mismatches fail-closed.
///
/// Callers cannot pass an unverified [`NpkgV3BundleDescriptor`]:
///
/// ```compile_fail,E0308
/// use molten_core::fabric_transport::{
///     HybridPqHandshakeOffer, NpkgV3BundleDescriptor, validate_hybrid_pq_handshake,
/// };
///
/// fn bypass(offer: &HybridPqHandshakeOffer, raw: &NpkgV3BundleDescriptor) {
///     let _ = validate_hybrid_pq_handshake(offer, raw);
/// }
/// ```
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn validate_hybrid_pq_handshake(
    offer: &HybridPqHandshakeOffer,
    admitted_bundle: &VerifiedNpkgV3Bundle,
) -> Result<HybridPqHandshakeReceipt, HybridPqIssue> {
    let descriptor = admitted_bundle.descriptor();
    validate_suite_and_protocol(offer)?;
    validate_pq_wire_bounds_and_verifications(offer)?;
    validate_transcript_and_bundle_binding(offer, descriptor)?;

    let receipt_ref = compute_hybrid_pq_receipt_ref(offer, descriptor);
    debug_assert!(crate::shared::is_canonical_blake3_ref(&receipt_ref));
    debug_assert_eq!(offer.local_transcript_ref, offer.remote_transcript_ref);
    Ok(HybridPqHandshakeReceipt {
        schema: HYBRID_PQ_RECEIPT_SCHEMA.to_string(),
        suite_id: offer.suite_id.clone(),
        protocol_alpn: offer.protocol_alpn.clone(),
        protocol_version: offer.protocol_version,
        local_endpoint_id: offer.local_endpoint_id.clone(),
        remote_endpoint_id: offer.remote_endpoint_id.clone(),
        transcript_ref: offer.local_transcript_ref.clone(),
        bundle_digest_ref: descriptor.bundle_digest_ref.clone(),
        bundle_proof_ref: offer.bundle_proof_ref.clone(),
        non_claims: HYBRID_PQ_NON_CLAIMS.to_vec(),
        receipt_ref,
    })
}

fn validate_suite_and_protocol(offer: &HybridPqHandshakeOffer) -> Result<(), HybridPqIssue> {
    validate_hybrid_pq_suite_id(&offer.suite_id)?;
    if offer.protocol_alpn != HYBRID_PQ_REQUIRED_ALPN {
        return Err(HybridPqIssue::InvalidProtocolAlpn);
    }
    if offer.protocol_version < 2 {
        return Err(HybridPqIssue::InvalidProtocolVersion);
    }
    if !kdf::is_valid_endpoint_id(&offer.local_endpoint_id)
        || !kdf::is_valid_endpoint_id(&offer.remote_endpoint_id)
        || offer.local_endpoint_id == offer.remote_endpoint_id
    {
        return Err(HybridPqIssue::InvalidEndpointIdentity);
    }
    Ok(())
}

fn validate_pq_wire_bounds_and_verifications(offer: &HybridPqHandshakeOffer) -> Result<(), HybridPqIssue> {
    if offer.x25519_key_share_bytes != X25519_KEY_SHARE_BYTES {
        return Err(HybridPqIssue::MalformedX25519KeyShare);
    }
    if offer.ml_kem_1024_ciphertext_bytes != ML_KEM_1024_CIPHERTEXT_BYTES {
        return Err(HybridPqIssue::MalformedMlKem1024Ciphertext);
    }
    if offer.verified_signatures.ml_dsa_87_signature_bytes() != ML_DSA_87_SIGNATURE_BYTES {
        return Err(HybridPqIssue::MalformedMlDsa87Signature);
    }
    if offer.verified_signatures.lms_hss_signature_bytes() < LMS_HSS_MIN_SIGNATURE_BYTES
        || offer.verified_signatures.lms_hss_signature_bytes() > LMS_HSS_MAX_SIGNATURE_BYTES
    {
        return Err(HybridPqIssue::MalformedLmsHssSignature);
    }
    if offer.lms_hss_max_leaves == 0 || offer.lms_hss_leaf_index >= offer.lms_hss_max_leaves {
        return Err(HybridPqIssue::LmsHssStateExhausted);
    }
    if let Some(prev_leaf) = offer.lms_hss_previous_leaf_index
        && offer.lms_hss_leaf_index <= prev_leaf
    {
        return Err(HybridPqIssue::LmsHssLeafRollbackDetected);
    }
    debug_assert_eq!(offer.x25519_key_share_bytes, X25519_KEY_SHARE_BYTES);
    debug_assert!(offer.lms_hss_leaf_index < offer.lms_hss_max_leaves);
    Ok(())
}

fn validate_transcript_and_bundle_binding(
    offer: &HybridPqHandshakeOffer,
    admitted_bundle: &NpkgV3BundleDescriptor,
) -> Result<(), HybridPqIssue> {
    if !crate::shared::is_canonical_blake3_ref(&offer.local_transcript_ref)
        || !crate::shared::is_canonical_blake3_ref(&offer.remote_transcript_ref)
    {
        return Err(HybridPqIssue::TranscriptMismatch);
    }
    if offer.local_transcript_ref != offer.remote_transcript_ref
        || offer.verified_signatures.transcript_ref() != offer.local_transcript_ref
    {
        return Err(HybridPqIssue::TranscriptMismatch);
    }
    if offer.bundle_proof_ref != admitted_bundle.proof_digest_ref
        || offer.verified_signatures.bundle_proof_ref() != admitted_bundle.proof_digest_ref
    {
        return Err(HybridPqIssue::BundleProofMismatch);
    }
    Ok(())
}

fn compute_hybrid_pq_receipt_ref(
    offer: &HybridPqHandshakeOffer,
    admitted_bundle: &NpkgV3BundleDescriptor,
) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(HYBRID_PQ_RECEIPT_DOMAIN);
    kdf::hash_len_prefixed(&mut hasher, offer.suite_id.as_bytes());
    kdf::hash_len_prefixed(&mut hasher, offer.protocol_alpn.as_bytes());
    hasher.update(&offer.protocol_version.to_le_bytes());
    kdf::hash_len_prefixed(&mut hasher, offer.local_endpoint_id.as_bytes());
    kdf::hash_len_prefixed(&mut hasher, offer.remote_endpoint_id.as_bytes());
    kdf::hash_len_prefixed(&mut hasher, offer.local_transcript_ref.as_bytes());
    kdf::hash_len_prefixed(&mut hasher, admitted_bundle.bundle_digest_ref.as_bytes());
    kdf::hash_len_prefixed(&mut hasher, offer.bundle_proof_ref.as_bytes());
    alloc::format!("blake3:{}", hasher.finalize().to_hex())
}

pub use constants::*;
pub use wire_sizes::*;
