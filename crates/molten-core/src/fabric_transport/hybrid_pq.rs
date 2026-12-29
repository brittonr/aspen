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

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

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

const HYBRID_PQ_RECEIPT_DOMAIN: &[u8] = b"molten.transport.hybrid-pq-handshake-receipt.v1\0";
const HYBRID_PQ_KDF_MATERIAL_DOMAIN: &[u8] = b"aspen-mesh-hybrid-pq-v1\0";
const HYBRID_PQ_TRANSCRIPT_DOMAIN: &[u8] = b"aspen-mesh-hybrid-pq-transcript-v1\0";
const HYBRID_PQ_INITIATOR_TX_CONTEXT: &str = "aspen-mesh-hybrid-pq-v1/initiator-to-responder";
const HYBRID_PQ_RESPONDER_TX_CONTEXT: &str = "aspen-mesh-hybrid-pq-v1/responder-to-initiator";

/// Explicit non-claims attached to pure descriptor and KDF validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HybridPqNonClaim {
    NoInCrateMlKem1024Implementation,
    NoInCrateMlDsa87Implementation,
    NoInCrateStatefulLmsHssSigning,
    RequiresAdmittedNpkgV3CryptoPortForLiveCrypto,
    StatefulLmsHssRequiresPersistentMonotonicNonRollbackCounter,
    InMemoryLmsHighWaterResetsOnRestartWithoutPersistentStore,
}

/// Complete non-claim list for `molten.transport.hybrid-pq.x25519-mlkem1024-mldsa87-lmshss.v1`.
pub const HYBRID_PQ_NON_CLAIMS: [HybridPqNonClaim; 6] = [
    HybridPqNonClaim::NoInCrateMlKem1024Implementation,
    HybridPqNonClaim::NoInCrateMlDsa87Implementation,
    HybridPqNonClaim::NoInCrateStatefulLmsHssSigning,
    HybridPqNonClaim::RequiresAdmittedNpkgV3CryptoPortForLiveCrypto,
    HybridPqNonClaim::StatefulLmsHssRequiresPersistentMonotonicNonRollbackCounter,
    HybridPqNonClaim::InMemoryLmsHighWaterResetsOnRestartWithoutPersistentStore,
];

/// Artifact packaging kind presented to `.npkg v3` admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BundleArtifactKind {
    NpkgV3,
    UnpkgUnproved,
}

/// Target architecture slice present in a fat `.npkg v3` bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TargetArchSlice {
    X86_64,
    Aarch64,
}

/// Pure `#![no_std]` descriptor for a fat `x86_64`+`aarch64` `.npkg v3` crypto bundle verified
/// by `NoStdLeanKernel` (`NLD1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpkgV3BundleDescriptor {
    pub schema: String,
    pub artifact_kind: BundleArtifactKind,
    pub bundle_digest_ref: String,
    pub proof_format_magic: String,
    pub proof_digest_ref: String,
    pub lean_kernel_version: String,
    pub lean_kernel_digest_ref: String,
    pub arch_slices: Vec<TargetArchSlice>,
    pub proved_algorithms: Vec<String>,
    pub replay_elapsed_us: u64,
    pub is_nld1_replay_verified: bool,
}

/// Pure `#![no_std]` handshake observation evaluated before activating a `molten/mesh-pool/2`
/// session under `molten.transport.hybrid-pq.x25519-mlkem1024-mldsa87-lmshss.v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridPqHandshakeOffer {
    pub suite_id: String,
    pub protocol_alpn: String,
    pub protocol_version: u32,
    pub local_endpoint_id: String,
    pub remote_endpoint_id: String,
    pub x25519_key_share_bytes: u64,
    pub ml_kem_1024_ciphertext_bytes: u64,
    pub ml_dsa_87_signature_bytes: u64,
    pub lms_hss_signature_bytes: u64,
    pub is_ml_dsa_87_verified: bool,
    pub is_lms_hss_verified: bool,
    pub lms_hss_leaf_index: u64,
    pub lms_hss_previous_leaf_index: Option<u64>,
    pub lms_hss_max_leaves: u64,
    pub local_transcript_ref: String,
    pub remote_transcript_ref: String,
    pub bundle_proof_ref: String,
}

/// Inputs for domain-separated BLAKE3 hybrid session key derivation (`aspen-mesh-hybrid-pq-v1`).
pub struct HybridPqSessionKeyInput<'a> {
    pub x25519_shared_secret: &'a [u8; 32],
    pub ml_kem_1024_shared_secret: &'a [u8; 32],
    pub local_endpoint_id: &'a str,
    pub remote_endpoint_id: &'a str,
    pub protocol_alpn: &'a str,
    pub protocol_version: u32,
    pub transcript_ref: &'a str,
    pub bundle_proof_ref: &'a str,
}

/// Typed fail-closed denial reasons for hybrid PQ suite negotiation and `.npkg v3` admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HybridPqIssue {
    UnprovedUnpkgRejected,
    InvalidBundleSchema,
    InvalidBundleDigest,
    MissingArchSlice,
    InvalidProofMagic,
    InvalidProofDigest,
    LeanKernelVersionMismatch,
    LeanKernelDigestMismatch,
    Nld1ReplayFailed,
    Nld1ReplayBudgetExceeded,
    MissingProvedAlgorithm,
    ClassicalOrDowngradeSuiteRejected,
    UnknownSuiteRejected,
    InvalidProtocolAlpn,
    InvalidProtocolVersion,
    InvalidEndpointIdentity,
    MalformedX25519KeyShare,
    MalformedMlKem1024Ciphertext,
    MalformedMlDsa87Signature,
    MalformedLmsHssSignature,
    MlDsa87VerificationFailed,
    LmsHssVerificationFailed,
    LmsHssLeafRollbackDetected,
    LmsHssStateExhausted,
    TranscriptMismatch,
    BundleProofMismatch,
    ZeroSharedSecret,
}

impl HybridPqIssue {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnprovedUnpkgRejected => "hybrid-pq-unpkg-rejected",
            Self::InvalidBundleSchema => "hybrid-pq-invalid-bundle-schema",
            Self::InvalidBundleDigest => "hybrid-pq-invalid-bundle-digest",
            Self::MissingArchSlice => "hybrid-pq-missing-fat-arch-slice",
            Self::InvalidProofMagic => "hybrid-pq-invalid-nld1-magic",
            Self::InvalidProofDigest => "hybrid-pq-invalid-proof-digest",
            Self::LeanKernelVersionMismatch => "hybrid-pq-lean-kernel-version-mismatch",
            Self::LeanKernelDigestMismatch => "hybrid-pq-lean-kernel-digest-mismatch",
            Self::Nld1ReplayFailed => "hybrid-pq-nld1-replay-failed",
            Self::Nld1ReplayBudgetExceeded => "hybrid-pq-nld1-replay-budget-exceeded",
            Self::MissingProvedAlgorithm => "hybrid-pq-missing-proved-algorithm",
            Self::ClassicalOrDowngradeSuiteRejected => "hybrid-pq-downgrade-rejected",
            Self::UnknownSuiteRejected => "hybrid-pq-unknown-suite-rejected",
            Self::InvalidProtocolAlpn => "hybrid-pq-invalid-alpn",
            Self::InvalidProtocolVersion => "hybrid-pq-invalid-protocol-version",
            Self::InvalidEndpointIdentity => "hybrid-pq-invalid-endpoint-identity",
            Self::MalformedX25519KeyShare => "hybrid-pq-malformed-x25519-key-share",
            Self::MalformedMlKem1024Ciphertext => "hybrid-pq-malformed-mlkem1024-ciphertext",
            Self::MalformedMlDsa87Signature => "hybrid-pq-malformed-mldsa87-signature",
            Self::MalformedLmsHssSignature => "hybrid-pq-malformed-lmshss-signature",
            Self::MlDsa87VerificationFailed => "hybrid-pq-mldsa87-verification-failed",
            Self::LmsHssVerificationFailed => "hybrid-pq-lmshss-verification-failed",
            Self::LmsHssLeafRollbackDetected => "hybrid-pq-lmshss-leaf-rollback-detected",
            Self::LmsHssStateExhausted => "hybrid-pq-lmshss-state-exhausted",
            Self::TranscriptMismatch => "hybrid-pq-transcript-mismatch",
            Self::BundleProofMismatch => "hybrid-pq-bundle-proof-mismatch",
            Self::ZeroSharedSecret => "hybrid-pq-zero-shared-secret",
        }
    }
}

/// Canonical redacted receipt emitted after a hybrid PQ handshake validates.
///
/// Never contains raw shared secrets, private keys, or session key bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridPqHandshakeReceipt {
    pub schema: String,
    pub suite_id: String,
    pub protocol_alpn: String,
    pub protocol_version: u32,
    pub local_endpoint_id: String,
    pub remote_endpoint_id: String,
    pub transcript_ref: String,
    pub bundle_digest_ref: String,
    pub bundle_proof_ref: String,
    pub non_claims: Vec<HybridPqNonClaim>,
    pub receipt_ref: String,
}

/// Validate a fat `x86_64`+`aarch64` `.npkg v3` crypto bundle descriptor fail-closed.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn validate_npkg_v3_crypto_bundle(
    bundle: &NpkgV3BundleDescriptor,
    expected_lean_kernel_digest_ref: &str,
) -> Result<(), HybridPqIssue> {
    match bundle.artifact_kind {
        BundleArtifactKind::UnpkgUnproved => return Err(HybridPqIssue::UnprovedUnpkgRejected),
        BundleArtifactKind::NpkgV3 => {}
    }
    if bundle.schema != NPKG_V3_BUNDLE_SCHEMA {
        return Err(HybridPqIssue::InvalidBundleSchema);
    }
    if !crate::shared::is_canonical_blake3_ref(&bundle.bundle_digest_ref) {
        return Err(HybridPqIssue::InvalidBundleDigest);
    }
    if bundle.proof_format_magic != NPKG_V3_PROOF_MAGIC {
        return Err(HybridPqIssue::InvalidProofMagic);
    }
    if !crate::shared::is_canonical_blake3_ref(&bundle.proof_digest_ref) {
        return Err(HybridPqIssue::InvalidProofDigest);
    }
    if bundle.lean_kernel_version != NO_STD_LEAN_KERNEL_VERSION {
        return Err(HybridPqIssue::LeanKernelVersionMismatch);
    }
    if !crate::shared::is_canonical_blake3_ref(expected_lean_kernel_digest_ref)
        || bundle.lean_kernel_digest_ref != expected_lean_kernel_digest_ref
    {
        return Err(HybridPqIssue::LeanKernelDigestMismatch);
    }
    if !bundle.is_nld1_replay_verified {
        return Err(HybridPqIssue::Nld1ReplayFailed);
    }
    if bundle.replay_elapsed_us > MAX_NLD1_REPLAY_BUDGET_US {
        return Err(HybridPqIssue::Nld1ReplayBudgetExceeded);
    }
    let has_x86_64 = bundle.arch_slices.contains(&TargetArchSlice::X86_64);
    let has_aarch64 = bundle.arch_slices.contains(&TargetArchSlice::Aarch64);
    if !has_x86_64 || !has_aarch64 {
        return Err(HybridPqIssue::MissingArchSlice);
    }
    for required_alg in REQUIRED_NPKG_V3_ALGORITHMS {
        if !bundle.proved_algorithms.iter().any(|alg| alg == required_alg) {
            return Err(HybridPqIssue::MissingProvedAlgorithm);
        }
    }
    Ok(())
}

/// Validate a hybrid PQ handshake offer against an admitted `.npkg v3` bundle descriptor.
///
/// Refuses `.unpkg`, classical-only / `ml-kem-768` downgrades, malformed key/ciphertext/signature
/// lengths, unverified `ML-DSA-87` / `LMS/HSS` proofs, stateful `LMS/HSS` leaf rollback or
/// exhaustion, and transcript mismatches fail-closed.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn validate_hybrid_pq_handshake(
    offer: &HybridPqHandshakeOffer,
    admitted_bundle: &NpkgV3BundleDescriptor,
    expected_lean_kernel_digest_ref: &str,
) -> Result<HybridPqHandshakeReceipt, HybridPqIssue> {
    validate_npkg_v3_crypto_bundle(admitted_bundle, expected_lean_kernel_digest_ref)?;
    validate_suite_and_protocol(offer)?;
    validate_pq_wire_bounds_and_verifications(offer)?;
    validate_transcript_and_bundle_binding(offer, admitted_bundle)?;

    let receipt_ref = compute_hybrid_pq_receipt_ref(offer, admitted_bundle);
    Ok(HybridPqHandshakeReceipt {
        schema: HYBRID_PQ_RECEIPT_SCHEMA.to_string(),
        suite_id: offer.suite_id.clone(),
        protocol_alpn: offer.protocol_alpn.clone(),
        protocol_version: offer.protocol_version,
        local_endpoint_id: offer.local_endpoint_id.clone(),
        remote_endpoint_id: offer.remote_endpoint_id.clone(),
        transcript_ref: offer.local_transcript_ref.clone(),
        bundle_digest_ref: admitted_bundle.bundle_digest_ref.clone(),
        bundle_proof_ref: offer.bundle_proof_ref.clone(),
        non_claims: HYBRID_PQ_NON_CLAIMS.to_vec(),
        receipt_ref,
    })
}

/// Inputs for computing the canonical hybrid PQ handshake transcript reference.
pub struct HybridPqTranscriptInput<'a> {
    pub suite_id: &'a str,
    pub protocol_alpn: &'a str,
    pub protocol_version: u32,
    pub initiator_endpoint_id: &'a str,
    pub responder_endpoint_id: &'a str,
    pub initiator_x25519_public_key: &'a [u8],
    pub responder_x25519_public_key: &'a [u8],
    pub ml_kem_1024_ciphertext: &'a [u8],
    pub bundle_proof_ref: &'a str,
}

/// Compute a canonical `blake3:<hex>` digest reference for `.npkg v3` bundle or proof bytes.
#[must_use]
pub fn compute_npkg_v3_blake3_ref(bytes: &[u8]) -> String {
    format!("blake3:{}", blake3::hash(bytes).to_hex())
}

/// Compute the canonical `blake3:<hex>` handshake transcript reference bound by both peers.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn compute_hybrid_pq_transcript_ref(input: &HybridPqTranscriptInput<'_>) -> Result<String, HybridPqIssue> {
    if input.suite_id != HYBRID_PQ_SUITE_ID {
        return Err(HybridPqIssue::ClassicalOrDowngradeSuiteRejected);
    }
    if input.protocol_alpn != HYBRID_PQ_REQUIRED_ALPN {
        return Err(HybridPqIssue::InvalidProtocolAlpn);
    }
    if input.protocol_version < 2 {
        return Err(HybridPqIssue::InvalidProtocolVersion);
    }
    if !is_valid_endpoint_id(input.initiator_endpoint_id)
        || !is_valid_endpoint_id(input.responder_endpoint_id)
        || input.initiator_endpoint_id == input.responder_endpoint_id
    {
        return Err(HybridPqIssue::InvalidEndpointIdentity);
    }
    if (input.initiator_x25519_public_key.len() as u64) != X25519_KEY_SHARE_BYTES
        || (input.responder_x25519_public_key.len() as u64) != X25519_KEY_SHARE_BYTES
    {
        return Err(HybridPqIssue::MalformedX25519KeyShare);
    }
    if (input.ml_kem_1024_ciphertext.len() as u64) != ML_KEM_1024_CIPHERTEXT_BYTES {
        return Err(HybridPqIssue::MalformedMlKem1024Ciphertext);
    }
    if !crate::shared::is_canonical_blake3_ref(input.bundle_proof_ref) {
        return Err(HybridPqIssue::BundleProofMismatch);
    }
    let mut hasher = blake3::Hasher::new();
    hasher.update(HYBRID_PQ_TRANSCRIPT_DOMAIN);
    hash_len_prefixed(&mut hasher, input.suite_id.as_bytes());
    hash_len_prefixed(&mut hasher, input.protocol_alpn.as_bytes());
    hasher.update(&input.protocol_version.to_le_bytes());
    hash_len_prefixed(&mut hasher, input.initiator_endpoint_id.as_bytes());
    hash_len_prefixed(&mut hasher, input.responder_endpoint_id.as_bytes());
    hash_len_prefixed(&mut hasher, input.initiator_x25519_public_key);
    hash_len_prefixed(&mut hasher, input.responder_x25519_public_key);
    hash_len_prefixed(&mut hasher, input.ml_kem_1024_ciphertext);
    hash_len_prefixed(&mut hasher, input.bundle_proof_ref.as_bytes());
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

/// Derive directional `(tx_key, rx_key)` traffic keys from the master hybrid session key.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
#[must_use]
pub fn derive_directional_hybrid_pq_keys(master_key: &[u8; 32], is_initiator: bool) -> ([u8; 32], [u8; 32]) {
    let i2r = blake3::derive_key(HYBRID_PQ_INITIATOR_TX_CONTEXT, master_key);
    let r2i = blake3::derive_key(HYBRID_PQ_RESPONDER_TX_CONTEXT, master_key);
    if is_initiator { (i2r, r2i) } else { (r2i, i2r) }
}

/// Derive a 32-byte hybrid session key from externally computed `X25519` and `ML-KEM-1024`
/// shared secrets using domain-separated BLAKE3 KDF (`aspen-mesh-hybrid-pq-v1`).
///
/// Fails closed if either shared secret is all-zero, endpoints are invalid, or transcript /
/// `.npkg v3` bundle proof references are not canonical `blake3:` digests.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn derive_hybrid_pq_session_key(input: &HybridPqSessionKeyInput<'_>) -> Result<[u8; 32], HybridPqIssue> {
    if is_all_zero_32(input.x25519_shared_secret) || is_all_zero_32(input.ml_kem_1024_shared_secret) {
        return Err(HybridPqIssue::ZeroSharedSecret);
    }
    if input.protocol_alpn != HYBRID_PQ_REQUIRED_ALPN {
        return Err(HybridPqIssue::InvalidProtocolAlpn);
    }
    if input.protocol_version < 2 {
        return Err(HybridPqIssue::InvalidProtocolVersion);
    }
    if !is_valid_endpoint_id(input.local_endpoint_id)
        || !is_valid_endpoint_id(input.remote_endpoint_id)
        || input.local_endpoint_id == input.remote_endpoint_id
    {
        return Err(HybridPqIssue::InvalidEndpointIdentity);
    }
    if !crate::shared::is_canonical_blake3_ref(input.transcript_ref) {
        return Err(HybridPqIssue::TranscriptMismatch);
    }
    if !crate::shared::is_canonical_blake3_ref(input.bundle_proof_ref) {
        return Err(HybridPqIssue::BundleProofMismatch);
    }

    let mut ikm_hasher = blake3::Hasher::new();
    ikm_hasher.update(HYBRID_PQ_KDF_MATERIAL_DOMAIN);
    ikm_hasher.update(input.x25519_shared_secret);
    ikm_hasher.update(input.ml_kem_1024_shared_secret);
    hash_len_prefixed(&mut ikm_hasher, HYBRID_PQ_SUITE_ID.as_bytes());
    hash_len_prefixed(&mut ikm_hasher, input.protocol_alpn.as_bytes());
    ikm_hasher.update(&input.protocol_version.to_le_bytes());
    hash_len_prefixed(&mut ikm_hasher, input.local_endpoint_id.as_bytes());
    hash_len_prefixed(&mut ikm_hasher, input.remote_endpoint_id.as_bytes());
    hash_len_prefixed(&mut ikm_hasher, input.transcript_ref.as_bytes());
    hash_len_prefixed(&mut ikm_hasher, input.bundle_proof_ref.as_bytes());
    let ikm = ikm_hasher.finalize();
    Ok(blake3::derive_key(HYBRID_PQ_KDF_DOMAIN, ikm.as_bytes()))
}

fn validate_suite_and_protocol(offer: &HybridPqHandshakeOffer) -> Result<(), HybridPqIssue> {
    if offer.suite_id != HYBRID_PQ_SUITE_ID {
        let lower = offer.suite_id.to_ascii_lowercase();
        if lower.contains("classical")
            || lower.contains("x25519-only")
            || lower.contains("ed25519-only")
            || lower.contains("mlkem768")
            || lower.contains("ml-kem-768")
            || lower.contains("mlkem512")
            || lower.contains("ml-kem-512")
            || lower.contains("mldsa65")
            || lower.contains("ml-dsa-65")
        {
            return Err(HybridPqIssue::ClassicalOrDowngradeSuiteRejected);
        }
        return Err(HybridPqIssue::UnknownSuiteRejected);
    }
    if offer.protocol_alpn != HYBRID_PQ_REQUIRED_ALPN {
        return Err(HybridPqIssue::InvalidProtocolAlpn);
    }
    if offer.protocol_version < 2 {
        return Err(HybridPqIssue::InvalidProtocolVersion);
    }
    if !is_valid_endpoint_id(&offer.local_endpoint_id)
        || !is_valid_endpoint_id(&offer.remote_endpoint_id)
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
    if offer.ml_dsa_87_signature_bytes != ML_DSA_87_SIGNATURE_BYTES {
        return Err(HybridPqIssue::MalformedMlDsa87Signature);
    }
    if offer.lms_hss_signature_bytes < LMS_HSS_MIN_SIGNATURE_BYTES
        || offer.lms_hss_signature_bytes > LMS_HSS_MAX_SIGNATURE_BYTES
    {
        return Err(HybridPqIssue::MalformedLmsHssSignature);
    }
    if !offer.is_ml_dsa_87_verified {
        return Err(HybridPqIssue::MlDsa87VerificationFailed);
    }
    if !offer.is_lms_hss_verified {
        return Err(HybridPqIssue::LmsHssVerificationFailed);
    }
    if offer.lms_hss_max_leaves == 0 || offer.lms_hss_leaf_index >= offer.lms_hss_max_leaves {
        return Err(HybridPqIssue::LmsHssStateExhausted);
    }
    if let Some(prev_leaf) = offer.lms_hss_previous_leaf_index
        && offer.lms_hss_leaf_index <= prev_leaf
    {
        return Err(HybridPqIssue::LmsHssLeafRollbackDetected);
    }
    Ok(())
}

fn validate_transcript_and_bundle_binding(
    offer: &HybridPqHandshakeOffer,
    admitted_bundle: &NpkgV3BundleDescriptor,
) -> Result<(), HybridPqIssue> {
    if !crate::shared::is_canonical_blake3_ref(&offer.local_transcript_ref)
        || !crate::shared::is_canonical_blake3_ref(&offer.remote_transcript_ref)
        || offer.local_transcript_ref != offer.remote_transcript_ref
    {
        return Err(HybridPqIssue::TranscriptMismatch);
    }
    if offer.bundle_proof_ref != admitted_bundle.proof_digest_ref {
        return Err(HybridPqIssue::BundleProofMismatch);
    }
    Ok(())
}

fn compute_hybrid_pq_receipt_ref(offer: &HybridPqHandshakeOffer, admitted_bundle: &NpkgV3BundleDescriptor) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(HYBRID_PQ_RECEIPT_DOMAIN);
    hash_len_prefixed(&mut hasher, offer.suite_id.as_bytes());
    hash_len_prefixed(&mut hasher, offer.protocol_alpn.as_bytes());
    hasher.update(&offer.protocol_version.to_le_bytes());
    hash_len_prefixed(&mut hasher, offer.local_endpoint_id.as_bytes());
    hash_len_prefixed(&mut hasher, offer.remote_endpoint_id.as_bytes());
    hash_len_prefixed(&mut hasher, offer.local_transcript_ref.as_bytes());
    hash_len_prefixed(&mut hasher, admitted_bundle.bundle_digest_ref.as_bytes());
    hash_len_prefixed(&mut hasher, offer.bundle_proof_ref.as_bytes());
    format!("blake3:{}", hasher.finalize().to_hex())
}

fn is_valid_endpoint_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= crate::fabric_transport::MAX_TRANSPORT_TEXT_BYTES
        && value.bytes().all(|byte| byte.is_ascii_graphic())
}

fn is_all_zero_32(bytes: &[u8; 32]) -> bool {
    let mut acc = 0_u8;
    for &b in bytes {
        acc |= b;
    }
    acc == 0
}

fn hash_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAN_DIGEST: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const BUNDLE_DIGEST: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const PROOF_DIGEST: &str = "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
    const TRANSCRIPT_DIGEST: &str = "blake3:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

    fn valid_bundle() -> NpkgV3BundleDescriptor {
        NpkgV3BundleDescriptor {
            schema: NPKG_V3_BUNDLE_SCHEMA.to_string(),
            artifact_kind: BundleArtifactKind::NpkgV3,
            bundle_digest_ref: BUNDLE_DIGEST.to_string(),
            proof_format_magic: NPKG_V3_PROOF_MAGIC.to_string(),
            proof_digest_ref: PROOF_DIGEST.to_string(),
            lean_kernel_version: NO_STD_LEAN_KERNEL_VERSION.to_string(),
            lean_kernel_digest_ref: LEAN_DIGEST.to_string(),
            arch_slices: vec![TargetArchSlice::X86_64, TargetArchSlice::Aarch64],
            proved_algorithms: vec![
                "ml-kem-1024".to_string(),
                "ml-dsa-87".to_string(),
                "lms-hss".to_string(),
            ],
            replay_elapsed_us: 1_420,
            is_nld1_replay_verified: true,
        }
    }

    fn valid_offer() -> HybridPqHandshakeOffer {
        HybridPqHandshakeOffer {
            suite_id: HYBRID_PQ_SUITE_ID.to_string(),
            protocol_alpn: HYBRID_PQ_REQUIRED_ALPN.to_string(),
            protocol_version: 2,
            local_endpoint_id: "peer-alpha-endpoint".to_string(),
            remote_endpoint_id: "peer-beta-endpoint".to_string(),
            x25519_key_share_bytes: X25519_KEY_SHARE_BYTES,
            ml_kem_1024_ciphertext_bytes: ML_KEM_1024_CIPHERTEXT_BYTES,
            ml_dsa_87_signature_bytes: ML_DSA_87_SIGNATURE_BYTES,
            lms_hss_signature_bytes: 2_560,
            is_ml_dsa_87_verified: true,
            is_lms_hss_verified: true,
            lms_hss_leaf_index: 5,
            lms_hss_previous_leaf_index: Some(4),
            lms_hss_max_leaves: 1_024,
            local_transcript_ref: TRANSCRIPT_DIGEST.to_string(),
            remote_transcript_ref: TRANSCRIPT_DIGEST.to_string(),
            bundle_proof_ref: PROOF_DIGEST.to_string(),
        }
    }

    // r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    #[test]
    fn hybrid_pq_handshake_admits_verified_npkg_v3_and_derives_key() {
        let bundle = valid_bundle();
        let offer = valid_offer();
        let receipt =
            validate_hybrid_pq_handshake(&offer, &bundle, LEAN_DIGEST).expect("valid hybrid PQ handshake should admit");
        assert_eq!(receipt.suite_id, HYBRID_PQ_SUITE_ID);
        assert_eq!(receipt.non_claims, HYBRID_PQ_NON_CLAIMS);
        assert!(crate::shared::is_canonical_blake3_ref(&receipt.receipt_ref));

        let k1 = derive_hybrid_pq_session_key(&HybridPqSessionKeyInput {
            x25519_shared_secret: &[0x11; 32],
            ml_kem_1024_shared_secret: &[0x22; 32],
            local_endpoint_id: &offer.local_endpoint_id,
            remote_endpoint_id: &offer.remote_endpoint_id,
            protocol_alpn: &offer.protocol_alpn,
            protocol_version: offer.protocol_version,
            transcript_ref: &offer.local_transcript_ref,
            bundle_proof_ref: &offer.bundle_proof_ref,
        })
        .expect("non-zero shared secrets should derive session key");

        let k2 = derive_hybrid_pq_session_key(&HybridPqSessionKeyInput {
            x25519_shared_secret: &[0x11; 32],
            ml_kem_1024_shared_secret: &[0x23; 32],
            local_endpoint_id: &offer.local_endpoint_id,
            remote_endpoint_id: &offer.remote_endpoint_id,
            protocol_alpn: &offer.protocol_alpn,
            protocol_version: offer.protocol_version,
            transcript_ref: &offer.local_transcript_ref,
            bundle_proof_ref: &offer.bundle_proof_ref,
        })
        .expect("different ML-KEM secret should derive distinct key");
        assert_ne!(k1, k2);
    }

    // r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    #[test]
    fn hybrid_pq_rejects_unpkg_downgrade_lms_rollback_and_zero_secret() {
        let mut unpkg = valid_bundle();
        unpkg.artifact_kind = BundleArtifactKind::UnpkgUnproved;
        assert_eq!(
            validate_hybrid_pq_handshake(&valid_offer(), &unpkg, LEAN_DIGEST),
            Err(HybridPqIssue::UnprovedUnpkgRejected)
        );

        let mut single_arch = valid_bundle();
        single_arch.arch_slices = vec![TargetArchSlice::X86_64];
        assert_eq!(
            validate_hybrid_pq_handshake(&valid_offer(), &single_arch, LEAN_DIGEST),
            Err(HybridPqIssue::MissingArchSlice)
        );

        let mut downgrade = valid_offer();
        downgrade.suite_id = "molten.transport.hybrid-pq.x25519-mlkem768.v1".to_string();
        assert_eq!(
            validate_hybrid_pq_handshake(&downgrade, &valid_bundle(), LEAN_DIGEST),
            Err(HybridPqIssue::ClassicalOrDowngradeSuiteRejected)
        );

        let mut rollback = valid_offer();
        rollback.lms_hss_leaf_index = 4;
        rollback.lms_hss_previous_leaf_index = Some(4);
        assert_eq!(
            validate_hybrid_pq_handshake(&rollback, &valid_bundle(), LEAN_DIGEST),
            Err(HybridPqIssue::LmsHssLeafRollbackDetected)
        );

        let zero_err = derive_hybrid_pq_session_key(&HybridPqSessionKeyInput {
            x25519_shared_secret: &[0x11; 32],
            ml_kem_1024_shared_secret: &[0_u8; 32],
            local_endpoint_id: "peer-a",
            remote_endpoint_id: "peer-b",
            protocol_alpn: HYBRID_PQ_REQUIRED_ALPN,
            protocol_version: 2,
            transcript_ref: TRANSCRIPT_DIGEST,
            bundle_proof_ref: PROOF_DIGEST,
        });
        assert_eq!(zero_err, Err(HybridPqIssue::ZeroSharedSecret));
    }
}
