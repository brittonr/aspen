//! Core wire types and cryptographic execution ports for the hybrid PQ mesh session gate.

/// Redacted 32-byte key buffer zeroized on drop without `unsafe`.
#[derive(Clone, PartialEq, Eq)]
pub struct RedactedMeshKey32([u8; 32]);

impl RedactedMeshKey32 {
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl Drop for RedactedMeshKey32 {
    fn drop(&mut self) {
        for byte in &mut self.0 {
            *byte = 0;
        }
        core::hint::black_box(&self.0);
    }
}

impl core::fmt::Debug for RedactedMeshKey32 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("RedactedMeshKey32([REDACTED])")
    }
}

/// Raw fat `x86_64`+`aarch64` `.npkg v3` bundle envelope submitted for `NoStdLeanKernel` (`NLD1`)
/// mesh crypto admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshNpkgV3BundleEnvelope {
    pub descriptor: molten_core::fabric_transport::NpkgV3BundleDescriptor,
    pub bundle_bytes: Vec<u8>,
    pub nld1_proof_bytes: Vec<u8>,
}

/// Port for in-process `#![no_std]` `NoStdLeanKernel` (`NLD1`) proof replay.
///
/// Returning `Ok(elapsed_us)` attests that the `NLD1` proof stream replayed cleanly against
/// `bundle_bytes` and `expected_lean_kernel_digest_ref`. Any replay failure MUST return
/// `Err(HybridPqIssue)` (typically [`HybridPqIssue::Nld1ReplayFailed`]).
pub trait MeshNld1VerifierPort {
    fn replay_nld1_proof(
        &self,
        bundle_bytes: &[u8],
        nld1_proof_bytes: &[u8],
        expected_lean_kernel_digest_ref: &str,
    ) -> Result<u64, molten_core::fabric_transport::HybridPqIssue>;
}

/// Wire material exchanged between two `IrohPeerMesh` (`molten/mesh-pool/2`) peers during hybrid
/// PQ session establishment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshHybridPqWireExchange {
    pub offered_suite_id: String,
    pub protocol_alpn: String,
    pub protocol_version: u32,
    pub initiator_endpoint_id: String,
    pub responder_endpoint_id: String,
    pub initiator_x25519_public_key: Vec<u8>,
    pub responder_x25519_public_key: Vec<u8>,
    pub ml_kem_1024_ciphertext: Vec<u8>,
    pub ml_dsa_87_peer_signature: Vec<u8>,
    pub lms_hss_root_anchor_id: String,
    pub lms_hss_root_signature: Vec<u8>,
    pub lms_hss_leaf_index: u64,
    pub lms_hss_max_leaves: u64,
    pub remote_claimed_transcript_ref: String,
}

/// Externally verified PQ KEM shared secrets and non-constructible [`VerifiedHybridPqSignatures`]
/// proof witness supplied by an admitted `.npkg v3` crypto provider.
///
/// Callers cannot forge `verified_signatures` without going through
/// [`molten_core::fabric_transport::verify_hybrid_pq_signatures`]:
///
/// ```compile_fail,E0451
/// use molten_transport_fabric::hybrid_pq_mesh::{
///     MeshVerifiedPqSecrets, RedactedMeshKey32, VerifiedHybridPqSignatures,
/// };
///
/// let _forged = MeshVerifiedPqSecrets {
///     x25519_shared_secret: RedactedMeshKey32::from_bytes([1_u8; 32]),
///     ml_kem_1024_shared_secret: RedactedMeshKey32::from_bytes([2_u8; 32]),
///     verified_signatures: VerifiedHybridPqSignatures {
///         ml_dsa_87_signature_bytes: 4_627,
///         lms_hss_signature_bytes: 2_048,
///         ml_dsa_87_sig_digest_ref: String::new(),
///         lms_hss_sig_digest_ref: String::new(),
///         transcript_ref: String::new(),
///         bundle_proof_ref: String::new(),
///         _private: (),
///     },
/// };
/// ```
///
/// ```compile_fail
/// use molten_transport_fabric::hybrid_pq_mesh::VerifiedHybridPqSignatures;
///
/// let _ = VerifiedHybridPqSignatures::from_verified_bytes(b"fake", b"fake");
/// ```
pub struct MeshVerifiedPqSecrets {
    pub x25519_shared_secret: RedactedMeshKey32,
    pub ml_kem_1024_shared_secret: RedactedMeshKey32,
    pub verified_signatures: molten_core::fabric_transport::VerifiedHybridPqSignatures,
}

/// Cryptographic execution port backed by an admitted fat `.npkg v3` bundle.
pub trait MeshHybridPqCryptoPort {
    fn decapsulate_and_verify(
        &self,
        admitted_bundle: &molten_core::fabric_transport::VerifiedNpkgV3Bundle,
        exchange: &MeshHybridPqWireExchange,
        computed_transcript_ref: &str,
    ) -> Result<MeshVerifiedPqSecrets, molten_core::fabric_transport::HybridPqIssue>;
}

/// Canonical Preserves hybrid PQ handshake admission result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedMeshHybridPqSession {
    pub receipt: molten_core::fabric_transport::HybridPqHandshakeReceipt,
    pub receipt_value: preserves::IOValue,
    pub tx_key: RedactedMeshKey32,
    pub rx_key: RedactedMeshKey32,
    pub replay_within_target_1500us: bool,
}

/// Canonical Preserves denial receipt for a rejected `.npkg v3` bundle or hybrid PQ handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridPqDenialReceipt {
    pub issue: molten_core::fabric_transport::HybridPqIssue,
    pub detail: String,
    pub receipt_ref: String,
    pub value: preserves::IOValue,
}
