//! Core value types, descriptors, issues, and receipts for hybrid post-quantum mesh transport.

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
#[octet::sealed_enum]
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

/// Pure `#![no_std]` untrusted static descriptor for a fat `x86_64`+`aarch64` `.npkg v3` crypto
/// bundle submitted for `NoStdLeanKernel` (`NLD1`) admission.
///
/// Admission MUST mint a non-constructible [`super::VerifiedNpkgV3Bundle`] via
/// [`super::validate_npkg_v3_crypto_bundle`] and a [`super::Nld1BundleReplayVerifierPort`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpkgV3BundleDescriptor {
    pub schema: alloc::string::String,
    pub artifact_kind: BundleArtifactKind,
    pub bundle_digest_ref: alloc::string::String,
    pub proof_format_magic: alloc::string::String,
    pub proof_digest_ref: alloc::string::String,
    pub lean_kernel_version: alloc::string::String,
    pub lean_kernel_digest_ref: alloc::string::String,
    pub arch_slices: alloc::vec::Vec<TargetArchSlice>,
    pub proved_algorithms: alloc::vec::Vec<alloc::string::String>,
}

/// Pure `#![no_std]` handshake observation evaluated before activating a `molten/mesh-pool/2`
/// session under `molten.transport.hybrid-pq.x25519-mlkem1024-mldsa87-lmshss.v1`.
///
/// Signature verification is carried as a non-constructible [`super::VerifiedHybridPqSignatures`]
/// proof witness rather than caller-asserted booleans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridPqHandshakeOffer {
    pub suite_id: alloc::string::String,
    pub protocol_alpn: alloc::string::String,
    pub protocol_version: u32,
    pub local_endpoint_id: alloc::string::String,
    pub remote_endpoint_id: alloc::string::String,
    pub x25519_key_share_bytes: u64,
    pub ml_kem_1024_ciphertext_bytes: u64,
    pub verified_signatures: super::VerifiedHybridPqSignatures,
    pub lms_hss_leaf_index: u64,
    pub lms_hss_previous_leaf_index: Option<u64>,
    pub lms_hss_max_leaves: u64,
    pub local_transcript_ref: alloc::string::String,
    pub remote_transcript_ref: alloc::string::String,
    pub bundle_proof_ref: alloc::string::String,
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

/// Typed fail-closed denial reasons for hybrid PQ suite negotiation and `.npkg v3` admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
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
    pub schema: alloc::string::String,
    pub suite_id: alloc::string::String,
    pub protocol_alpn: alloc::string::String,
    pub protocol_version: u32,
    pub local_endpoint_id: alloc::string::String,
    pub remote_endpoint_id: alloc::string::String,
    pub transcript_ref: alloc::string::String,
    pub bundle_digest_ref: alloc::string::String,
    pub bundle_proof_ref: alloc::string::String,
    pub non_claims: alloc::vec::Vec<HybridPqNonClaim>,
    pub receipt_ref: alloc::string::String,
}
