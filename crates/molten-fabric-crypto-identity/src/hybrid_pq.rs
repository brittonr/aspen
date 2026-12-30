//! Hybrid post-quantum (`X25519 + ML-KEM-1024 + ML-DSA-87 + LMS/HSS`) `.npkg v3` bundle
//! admission, suite negotiation, stateful `LMS/HSS` non-rollback tracking, and domain-separated
//! BLAKE3 session key derivation shell for `IrohPeerMesh` (`molten/mesh-pool/2`).
//!
//! # Honest Cryptographic Non-Claims
//! `Cargo.lock` carries zero native `ml-kem`, `ml-dsa`, `lms-hss`, or `x25519-dalek` crates.
//! This shell enforces `.npkg v3` `NoStdLeanKernel` (`NLD1`) admission, `.unpkg` refusal,
//! downgrade refusal, transcript binding, monotonic `LMS/HSS` leaf-index non-rollback, and real
//! domain-separated BLAKE3 session key derivation (`aspen-mesh-hybrid-pq-v1`), while delegating
//! actual `X25519` / `ML-KEM-1024` / `ML-DSA-87` / `LMS/HSS` cryptographic execution to an
//! explicitly admitted [`HybridPqCryptoPort`] backed by a verified fat `x86_64`+`aarch64`
//! `.npkg v3` bundle.

use molten_core::fabric_transport::Nld1BundleReplayVerifierPort;
pub use molten_core::fabric_transport::VerifiedHybridPqSignatures;
pub use molten_core::fabric_transport::VerifiedNpkgV3Bundle;

const NLD1_MAGIC_BYTES: &[u8; 4] = b"NLD1";
const MAX_LMS_TRACKED_ANCHORS: usize = 4_096;

/// Redacted 32-byte key container that zeroes key bytes on drop without `unsafe`.
#[derive(Clone, PartialEq, Eq)]
pub struct RedactedSessionKey32([u8; 32]);

impl RedactedSessionKey32 {
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl Drop for RedactedSessionKey32 {
    fn drop(&mut self) {
        for byte in &mut self.0 {
            *byte = 0;
        }
        core::hint::black_box(&self.0);
    }
}

impl core::fmt::Debug for RedactedSessionKey32 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("RedactedSessionKey32([REDACTED])")
    }
}

/// Raw fat `x86_64`+`aarch64` `.npkg v3` crypto bundle artifact presented for admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpkgV3BundleEnvelope {
    pub descriptor: molten_core::fabric_transport::NpkgV3BundleDescriptor,
    pub bundle_bytes: Vec<u8>,
    pub nld1_proof_bytes: Vec<u8>,
}

/// Port interface to the in-process `#![no_std]` `NoStdLeanKernel` (`NLD1`) proof replayer.
///
/// Returning `Ok(elapsed_us)` attests that the `NLD1` proof stream replayed cleanly against
/// `bundle_bytes` and `expected_lean_kernel_digest_ref`. Any replay failure MUST return
/// `Err(HybridPqIssue)` (typically [`HybridPqIssue::Nld1ReplayFailed`]).
pub trait NoStdLeanKernelPort {
    fn replay_nld1_proof(
        &self,
        bundle_bytes: &[u8],
        nld1_proof_bytes: &[u8],
        expected_lean_kernel_digest_ref: &str,
    ) -> Result<u64, molten_core::fabric_transport::HybridPqIssue>;
}

/// Non-constructible proof-verified `.npkg v3` crypto bundle admitted for `IrohPeerMesh` hybrid
/// PQ sessions.
///
/// Minted exclusively by [`admit_npkg_v3_crypto_bundle`] via [`NoStdLeanKernelPort`]:
///
/// ```compile_fail,E0451
/// use molten_fabric_crypto_identity::hybrid_pq::AdmittedNpkgV3CryptoBundle;
///
/// fn forge(verified_bundle: molten_core::fabric_transport::VerifiedNpkgV3Bundle) {
///     let _ = AdmittedNpkgV3CryptoBundle {
///         verified_bundle,
///         _private: (),
///     };
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedNpkgV3CryptoBundle {
    verified_bundle: VerifiedNpkgV3Bundle,
    _private: (),
}

impl AdmittedNpkgV3CryptoBundle {
    #[must_use]
    pub const fn verified_bundle(&self) -> &VerifiedNpkgV3Bundle {
        &self.verified_bundle
    }

    #[must_use]
    pub const fn descriptor(&self) -> &molten_core::fabric_transport::NpkgV3BundleDescriptor {
        self.verified_bundle.descriptor()
    }

    #[must_use]
    pub fn expected_lean_kernel_digest_ref(&self) -> &str {
        self.verified_bundle.expected_lean_kernel_digest_ref()
    }

    #[must_use]
    pub const fn replay_elapsed_us(&self) -> u64 {
        self.verified_bundle.replay_elapsed_us()
    }
}

struct EnvelopeReplayAdapter<'a> {
    verifier: &'a dyn NoStdLeanKernelPort,
    bundle_bytes: &'a [u8],
    nld1_proof_bytes: &'a [u8],
}

impl Nld1BundleReplayVerifierPort for EnvelopeReplayAdapter<'_> {
    fn verify_nld1_replay(
        &self,
        _bundle: &molten_core::fabric_transport::NpkgV3BundleDescriptor,
        expected_lean_kernel_digest_ref: &str,
    ) -> Result<u64, molten_core::fabric_transport::HybridPqIssue> {
        self.verifier
            .replay_nld1_proof(self.bundle_bytes, self.nld1_proof_bytes, expected_lean_kernel_digest_ref)
    }
}

/// Admit a fat `x86_64`+`aarch64` `.npkg v3` crypto bundle fail-closed via `NoStdLeanKernel`.
///
/// Rejects `.unpkg`, mismatched bundle/proof BLAKE3 digests, corrupted `NLD1` magic, missing
/// architecture slices, wrong Lean 4.35 digest, or exceeded replay budget.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn admit_npkg_v3_crypto_bundle(
    envelope: &NpkgV3BundleEnvelope,
    verifier: &dyn NoStdLeanKernelPort,
    expected_lean_kernel_digest_ref: &str,
) -> Result<AdmittedNpkgV3CryptoBundle, molten_core::fabric_transport::HybridPqIssue> {
    match envelope.descriptor.artifact_kind {
        molten_core::fabric_transport::BundleArtifactKind::UnpkgUnproved => {
            return Err(molten_core::fabric_transport::HybridPqIssue::UnprovedUnpkgRejected);
        }
        molten_core::fabric_transport::BundleArtifactKind::NpkgV3 => {}
    }
    if envelope.bundle_bytes.is_empty() {
        return Err(molten_core::fabric_transport::HybridPqIssue::InvalidBundleDigest);
    }
    if !envelope.nld1_proof_bytes.starts_with(NLD1_MAGIC_BYTES) {
        return Err(molten_core::fabric_transport::HybridPqIssue::InvalidProofMagic);
    }
    let observed_bundle_digest = molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&envelope.bundle_bytes);
    if observed_bundle_digest != envelope.descriptor.bundle_digest_ref {
        return Err(molten_core::fabric_transport::HybridPqIssue::InvalidBundleDigest);
    }
    let observed_proof_digest = molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&envelope.nld1_proof_bytes);
    if observed_proof_digest != envelope.descriptor.proof_digest_ref {
        return Err(molten_core::fabric_transport::HybridPqIssue::InvalidProofDigest);
    }

    let adapter = EnvelopeReplayAdapter {
        verifier,
        bundle_bytes: &envelope.bundle_bytes,
        nld1_proof_bytes: &envelope.nld1_proof_bytes,
    };
    let verified_bundle = molten_core::fabric_transport::validate_npkg_v3_crypto_bundle(
        &envelope.descriptor,
        expected_lean_kernel_digest_ref,
        &adapter,
    )?;

    Ok(AdmittedNpkgV3CryptoBundle {
        verified_bundle,
        _private: (),
    })
}

/// Wire handshake material exchanged between two `IrohPeerMesh` (`molten/mesh-pool/2`) peers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridPqPeerWireExchange {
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

/// Externally verified cryptographic outputs supplied by an admitted `.npkg v3` crypto provider.
///
/// Signature verification failures MUST return `Err(HybridPqIssue)` directly from
/// [`HybridPqCryptoPort::decapsulate_and_verify`]. Callers cannot forge `verified_signatures`
/// without going through [`molten_core::fabric_transport::verify_hybrid_pq_signatures`]:
///
/// ```compile_fail,E0451
/// use molten_fabric_crypto_identity::hybrid_pq::{
///     RedactedSessionKey32, VerifiedHybridPqSecrets, VerifiedHybridPqSignatures,
/// };
///
/// let _forged = VerifiedHybridPqSecrets {
///     x25519_shared_secret: RedactedSessionKey32::from_bytes([1_u8; 32]),
///     ml_kem_1024_shared_secret: RedactedSessionKey32::from_bytes([2_u8; 32]),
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
pub struct VerifiedHybridPqSecrets {
    pub x25519_shared_secret: RedactedSessionKey32,
    pub ml_kem_1024_shared_secret: RedactedSessionKey32,
    pub verified_signatures: VerifiedHybridPqSignatures,
}

/// Cryptographic execution port backed by an admitted fat `.npkg v3` kernel bundle.
///
/// Aspen's workspace keeps `0` third-party PQ crates in `Cargo.lock`; production deployments bind
/// this port to the `NoStdLeanKernel`-admitted `.npkg v3` binary kernels rather than substituting
/// stand-in hash functions.
pub trait HybridPqCryptoPort {
    fn decapsulate_and_verify(
        &self,
        bundle: &AdmittedNpkgV3CryptoBundle,
        exchange: &HybridPqPeerWireExchange,
        computed_transcript_ref: &str,
    ) -> Result<VerifiedHybridPqSecrets, molten_core::fabric_transport::HybridPqIssue>;
}

/// Established hybrid PQ session with redacted traffic keys and canonical handshake receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridPqEstablishedSession {
    pub receipt: molten_core::fabric_transport::HybridPqHandshakeReceipt,
    pub tx_key: RedactedSessionKey32,
    pub rx_key: RedactedSessionKey32,
    pub non_claims: Vec<molten_core::fabric_transport::HybridPqNonClaim>,
}

struct OfferBuildContext<'a> {
    exchange: &'a HybridPqPeerWireExchange,
    verified_signatures: VerifiedHybridPqSignatures,
    transcript_ref: &'a str,
    is_initiator: bool,
    persisted_prev: Option<u64>,
}

/// Durable non-rollback persistence port for stateful `LMS/HSS` leaf high-water counters.
///
/// Without a persistent implementation backed by monotonic host/TPM storage, in-memory tracking
/// resets across process restarts (declared in
/// [`HybridPqNonClaim::InMemoryLmsHighWaterResetsOnRestartWithoutPersistentStore`]).
pub trait LmsLeafStateStorePort {
    fn load_high_water(&self, anchor_id: &str) -> Result<Option<u64>, molten_core::fabric_transport::HybridPqIssue>;
    fn persist_high_water(
        &mut self,
        anchor_id: &str,
        leaf_index: u64,
    ) -> Result<(), molten_core::fabric_transport::HybridPqIssue>;
}

/// Negotiates `molten.transport.hybrid-pq.x25519-mlkem1024-mldsa87-lmshss.v1` sessions and
/// tracks monotonic non-rollback `LMS/HSS` leaf counters per root trust anchor (in-memory, with
/// optional durable [`LmsLeafStateStorePort`] persistence across restarts).
#[derive(Debug, Clone)]
pub struct HybridPqSessionNegotiator {
    admitted_bundle: AdmittedNpkgV3CryptoBundle,
    lms_leaf_high_water: std::collections::BTreeMap<String, u64>,
}

impl HybridPqSessionNegotiator {
    #[must_use]
    pub const fn new(admitted_bundle: AdmittedNpkgV3CryptoBundle) -> Self {
        Self {
            admitted_bundle,
            lms_leaf_high_water: std::collections::BTreeMap::new(),
        }
    }

    #[must_use]
    pub const fn admitted_bundle(&self) -> &AdmittedNpkgV3CryptoBundle {
        &self.admitted_bundle
    }

    /// Establish a hybrid PQ session on `molten/mesh-pool/2` using in-memory `LMS/HSS` tracking
    /// (resets on restart; see
    /// [`HybridPqNonClaim::InMemoryLmsHighWaterResetsOnRestartWithoutPersistentStore`]).
    // r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    pub fn establish_session(
        &mut self,
        crypto_port: &dyn HybridPqCryptoPort,
        exchange: &HybridPqPeerWireExchange,
        is_initiator: bool,
    ) -> Result<HybridPqEstablishedSession, molten_core::fabric_transport::HybridPqIssue> {
        self.establish_session_inner(crypto_port, None, exchange, is_initiator)
    }

    /// Establish a hybrid PQ session backed by a durable [`LmsLeafStateStorePort`] so `LMS/HSS`
    /// monotonic leaf non-rollback enforcement survives process restarts.
    // r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    pub fn establish_session_with_lms_store(
        &mut self,
        crypto_port: &dyn HybridPqCryptoPort,
        lms_store: &mut dyn LmsLeafStateStorePort,
        exchange: &HybridPqPeerWireExchange,
        is_initiator: bool,
    ) -> Result<HybridPqEstablishedSession, molten_core::fabric_transport::HybridPqIssue> {
        self.establish_session_inner(crypto_port, Some(lms_store), exchange, is_initiator)
    }

    fn establish_session_inner(
        &mut self,
        crypto_port: &dyn HybridPqCryptoPort,
        lms_store: Option<&mut dyn LmsLeafStateStorePort>,
        exchange: &HybridPqPeerWireExchange,
        is_initiator: bool,
    ) -> Result<HybridPqEstablishedSession, molten_core::fabric_transport::HybridPqIssue> {
        molten_core::fabric_transport::validate_hybrid_pq_suite_id(&exchange.offered_suite_id)?;
        let transcript_ref = molten_core::fabric_transport::compute_hybrid_pq_transcript_ref(
            &molten_core::fabric_transport::HybridPqTranscriptInput {
                suite_id: &exchange.offered_suite_id,
                protocol_alpn: &exchange.protocol_alpn,
                protocol_version: exchange.protocol_version,
                initiator_endpoint_id: &exchange.initiator_endpoint_id,
                responder_endpoint_id: &exchange.responder_endpoint_id,
                initiator_x25519_public_key: &exchange.initiator_x25519_public_key,
                responder_x25519_public_key: &exchange.responder_x25519_public_key,
                ml_kem_1024_ciphertext: &exchange.ml_kem_1024_ciphertext,
                bundle_proof_ref: &self.admitted_bundle.descriptor().proof_digest_ref,
            },
        )?;

        let secrets = crypto_port.decapsulate_and_verify(&self.admitted_bundle, exchange, &transcript_ref)?;
        let expected_mldsa_digest =
            molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&exchange.ml_dsa_87_peer_signature);
        if secrets.verified_signatures.ml_dsa_87_sig_digest_ref() != expected_mldsa_digest {
            return Err(molten_core::fabric_transport::HybridPqIssue::MlDsa87VerificationFailed);
        }
        let expected_lms_digest =
            molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&exchange.lms_hss_root_signature);
        if secrets.verified_signatures.lms_hss_sig_digest_ref() != expected_lms_digest {
            return Err(molten_core::fabric_transport::HybridPqIssue::LmsHssVerificationFailed);
        }

        let persisted_prev = match lms_store.as_deref() {
            Some(store) => store.load_high_water(&exchange.lms_hss_root_anchor_id)?,
            None => None,
        };
        let offer = self.build_handshake_offer(OfferBuildContext {
            exchange,
            verified_signatures: secrets.verified_signatures,
            transcript_ref: &transcript_ref,
            is_initiator,
            persisted_prev,
        });
        let receipt = molten_core::fabric_transport::validate_hybrid_pq_handshake(
            &offer,
            self.admitted_bundle.verified_bundle(),
        )?;

        let master = RedactedSessionKey32::from_bytes(molten_core::fabric_transport::derive_hybrid_pq_session_key(
            &molten_core::fabric_transport::HybridPqSessionKeyInput {
                x25519_shared_secret: secrets.x25519_shared_secret.as_bytes(),
                ml_kem_1024_shared_secret: secrets.ml_kem_1024_shared_secret.as_bytes(),
                local_endpoint_id: &exchange.initiator_endpoint_id,
                remote_endpoint_id: &exchange.responder_endpoint_id,
                protocol_alpn: molten_core::fabric_transport::HYBRID_PQ_REQUIRED_ALPN,
                protocol_version: exchange.protocol_version,
                transcript_ref: &transcript_ref,
                bundle_proof_ref: &self.admitted_bundle.descriptor().proof_digest_ref,
            },
        )?);
        let (tx_bytes, rx_bytes) =
            molten_core::fabric_transport::derive_directional_hybrid_pq_keys(master.as_bytes(), is_initiator);
        if let Some(store) = lms_store {
            store.persist_high_water(&exchange.lms_hss_root_anchor_id, exchange.lms_hss_leaf_index)?;
        }
        self.record_lms_leaf_high_water(&exchange.lms_hss_root_anchor_id, exchange.lms_hss_leaf_index)?;

        Ok(HybridPqEstablishedSession {
            receipt,
            tx_key: RedactedSessionKey32::from_bytes(tx_bytes),
            rx_key: RedactedSessionKey32::from_bytes(rx_bytes),
            non_claims: molten_core::fabric_transport::HYBRID_PQ_NON_CLAIMS.to_vec(),
        })
    }

    fn build_handshake_offer(
        &self,
        ctx: OfferBuildContext<'_>,
    ) -> molten_core::fabric_transport::HybridPqHandshakeOffer {
        let exchange = ctx.exchange;
        let mem_prev = self.lms_leaf_high_water.get(&exchange.lms_hss_root_anchor_id).copied();
        let previous_leaf = match (mem_prev, ctx.persisted_prev) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let (local_ep, remote_ep) = if ctx.is_initiator {
            (&exchange.initiator_endpoint_id, &exchange.responder_endpoint_id)
        } else {
            (&exchange.responder_endpoint_id, &exchange.initiator_endpoint_id)
        };
        molten_core::fabric_transport::HybridPqHandshakeOffer {
            suite_id: exchange.offered_suite_id.clone(),
            protocol_alpn: exchange.protocol_alpn.clone(),
            protocol_version: exchange.protocol_version,
            local_endpoint_id: local_ep.clone(),
            remote_endpoint_id: remote_ep.clone(),
            x25519_key_share_bytes: exchange.responder_x25519_public_key.len() as u64,
            ml_kem_1024_ciphertext_bytes: exchange.ml_kem_1024_ciphertext.len() as u64,
            verified_signatures: ctx.verified_signatures,
            lms_hss_leaf_index: exchange.lms_hss_leaf_index,
            lms_hss_previous_leaf_index: previous_leaf,
            lms_hss_max_leaves: exchange.lms_hss_max_leaves,
            local_transcript_ref: ctx.transcript_ref.to_owned(),
            remote_transcript_ref: exchange.remote_claimed_transcript_ref.clone(),
            bundle_proof_ref: self.admitted_bundle.descriptor().proof_digest_ref.clone(),
        }
    }

    fn record_lms_leaf_high_water(
        &mut self,
        anchor_id: &str,
        leaf_index: u64,
    ) -> Result<(), molten_core::fabric_transport::HybridPqIssue> {
        if anchor_id.is_empty() {
            return Err(molten_core::fabric_transport::HybridPqIssue::InvalidEndpointIdentity);
        }
        if !self.lms_leaf_high_water.contains_key(anchor_id)
            && self.lms_leaf_high_water.len() >= MAX_LMS_TRACKED_ANCHORS
        {
            return Err(molten_core::fabric_transport::HybridPqIssue::LmsHssStateExhausted);
        }
        self.lms_leaf_high_water.insert(anchor_id.to_owned(), leaf_index);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use molten_core::fabric_transport::HybridPqSignatureVerifierPort;

    use super::*;

    const LEAN_DIGEST: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
    const ML_KEM_1024_CT_LEN: usize = 1_568;
    const ML_DSA_87_SIG_LEN: usize = 4_627;

    #[derive(Clone, Copy)]
    enum TestReplayBehavior {
        Verified { elapsed_us: u64 },
        Reject,
    }

    struct TestLeanVerifier(TestReplayBehavior);

    impl NoStdLeanKernelPort for TestLeanVerifier {
        fn replay_nld1_proof(
            &self,
            _bundle_bytes: &[u8],
            nld1_proof_bytes: &[u8],
            _expected_lean_kernel_digest_ref: &str,
        ) -> Result<u64, molten_core::fabric_transport::HybridPqIssue> {
            match self.0 {
                TestReplayBehavior::Verified { elapsed_us } if nld1_proof_bytes.starts_with(b"NLD1") => Ok(elapsed_us),
                TestReplayBehavior::Verified { .. } | TestReplayBehavior::Reject => {
                    Err(molten_core::fabric_transport::HybridPqIssue::Nld1ReplayFailed)
                }
            }
        }
    }

    #[derive(Clone, Copy)]
    enum TestSignatureBehavior {
        AcceptBoth,
        RejectMlDsa87,
        RejectLmsHss,
        MismatchMlDsa87Bytes,
    }

    /// Explicit test-only stub seam supplying fixed shared secrets and typed verification behavior.
    /// Never used for production cryptography.
    struct TestOnlyStubHybridPqPort {
        x25519_secret: [u8; 32],
        ml_kem_secret: [u8; 32],
        signature_behavior: TestSignatureBehavior,
    }

    impl HybridPqSignatureVerifierPort for TestOnlyStubHybridPqPort {
        fn verify_hybrid_pq_signatures(
            &self,
            _admitted_bundle: &VerifiedNpkgV3Bundle,
            _input: &molten_core::fabric_transport::HybridPqSignatureVerifyInput<'_>,
        ) -> Result<(), molten_core::fabric_transport::HybridPqIssue> {
            match self.signature_behavior {
                TestSignatureBehavior::AcceptBoth | TestSignatureBehavior::MismatchMlDsa87Bytes => Ok(()),
                TestSignatureBehavior::RejectMlDsa87 => {
                    Err(molten_core::fabric_transport::HybridPqIssue::MlDsa87VerificationFailed)
                }
                TestSignatureBehavior::RejectLmsHss => {
                    Err(molten_core::fabric_transport::HybridPqIssue::LmsHssVerificationFailed)
                }
            }
        }
    }

    impl HybridPqCryptoPort for TestOnlyStubHybridPqPort {
        fn decapsulate_and_verify(
            &self,
            bundle: &AdmittedNpkgV3CryptoBundle,
            exchange: &HybridPqPeerWireExchange,
            computed_transcript_ref: &str,
        ) -> Result<VerifiedHybridPqSecrets, molten_core::fabric_transport::HybridPqIssue> {
            let mismatched_sig = vec![0x99; ML_DSA_87_SIG_LEN];
            let ml_dsa_87_signature = match self.signature_behavior {
                TestSignatureBehavior::MismatchMlDsa87Bytes => mismatched_sig.as_slice(),
                TestSignatureBehavior::AcceptBoth
                | TestSignatureBehavior::RejectMlDsa87
                | TestSignatureBehavior::RejectLmsHss => exchange.ml_dsa_87_peer_signature.as_slice(),
            };
            let verified_signatures = molten_core::fabric_transport::verify_hybrid_pq_signatures(
                bundle.verified_bundle(),
                &molten_core::fabric_transport::HybridPqSignatureVerifyInput {
                    ml_dsa_87_signature,
                    lms_hss_signature: &exchange.lms_hss_root_signature,
                    transcript_ref: computed_transcript_ref,
                    bundle_proof_ref: &bundle.descriptor().proof_digest_ref,
                },
                self,
            )?;
            Ok(VerifiedHybridPqSecrets {
                x25519_shared_secret: RedactedSessionKey32::from_bytes(self.x25519_secret),
                ml_kem_1024_shared_secret: RedactedSessionKey32::from_bytes(self.ml_kem_secret),
                verified_signatures,
            })
        }
    }

    fn sample_envelope(kind: molten_core::fabric_transport::BundleArtifactKind) -> NpkgV3BundleEnvelope {
        let bundle_bytes = b"fat-x86_64-aarch64-npkg-v3-crypto-payload".to_vec();
        let nld1_proof_bytes = b"NLD1-lean-4.35-deterministic-proof-stream".to_vec();
        NpkgV3BundleEnvelope {
            descriptor: molten_core::fabric_transport::NpkgV3BundleDescriptor {
                schema: molten_core::fabric_transport::NPKG_V3_BUNDLE_SCHEMA.to_owned(),
                artifact_kind: kind,
                bundle_digest_ref: molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&bundle_bytes),
                proof_format_magic: molten_core::fabric_transport::NPKG_V3_PROOF_MAGIC.to_owned(),
                proof_digest_ref: molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&nld1_proof_bytes),
                lean_kernel_version: molten_core::fabric_transport::NO_STD_LEAN_KERNEL_VERSION.to_owned(),
                lean_kernel_digest_ref: LEAN_DIGEST.to_owned(),
                arch_slices: vec![
                    molten_core::fabric_transport::TargetArchSlice::X86_64,
                    molten_core::fabric_transport::TargetArchSlice::Aarch64,
                ],
                proved_algorithms: vec!["ml-kem-1024".to_owned(), "ml-dsa-87".to_owned(), "lms-hss".to_owned()],
            },
            bundle_bytes,
            nld1_proof_bytes,
        }
    }

    fn sample_exchange(
        bundle: &AdmittedNpkgV3CryptoBundle,
        leaf_index: u64,
    ) -> Result<HybridPqPeerWireExchange, molten_core::fabric_transport::HybridPqIssue> {
        let init_x25519 = vec![0xA1; 32];
        let resp_x25519 = vec![0xB2; 32];
        let ct = vec![0xC3; ML_KEM_1024_CT_LEN];
        let transcript = molten_core::fabric_transport::compute_hybrid_pq_transcript_ref(
            &molten_core::fabric_transport::HybridPqTranscriptInput {
                suite_id: molten_core::fabric_transport::HYBRID_PQ_SUITE_ID,
                protocol_alpn: molten_core::fabric_transport::HYBRID_PQ_REQUIRED_ALPN,
                protocol_version: 2,
                initiator_endpoint_id: "node-alpha",
                responder_endpoint_id: "node-beta",
                initiator_x25519_public_key: &init_x25519,
                responder_x25519_public_key: &resp_x25519,
                ml_kem_1024_ciphertext: &ct,
                bundle_proof_ref: &bundle.descriptor().proof_digest_ref,
            },
        )?;

        Ok(HybridPqPeerWireExchange {
            offered_suite_id: molten_core::fabric_transport::HYBRID_PQ_SUITE_ID.to_owned(),
            protocol_alpn: molten_core::fabric_transport::HYBRID_PQ_REQUIRED_ALPN.to_owned(),
            protocol_version: 2,
            initiator_endpoint_id: "node-alpha".to_owned(),
            responder_endpoint_id: "node-beta".to_owned(),
            initiator_x25519_public_key: init_x25519,
            responder_x25519_public_key: resp_x25519,
            ml_kem_1024_ciphertext: ct,
            ml_dsa_87_peer_signature: vec![0xD4; ML_DSA_87_SIG_LEN],
            lms_hss_root_anchor_id: "root-epoch-2026".to_owned(),
            lms_hss_root_signature: vec![0xE5; 2_048],
            lms_hss_leaf_index: leaf_index,
            lms_hss_max_leaves: 64,
            remote_claimed_transcript_ref: transcript,
        })
    }

    // r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    #[test]
    fn npkg_v3_admission_rejects_unpkg_and_corrupted_nld1_and_admits_valid_fat_bundle() {
        let verifier = TestLeanVerifier(TestReplayBehavior::Verified { elapsed_us: 1_450 });
        let unpkg = sample_envelope(molten_core::fabric_transport::BundleArtifactKind::UnpkgUnproved);
        assert_eq!(
            admit_npkg_v3_crypto_bundle(&unpkg, &verifier, LEAN_DIGEST),
            Err(molten_core::fabric_transport::HybridPqIssue::UnprovedUnpkgRejected)
        );

        let mut bad_magic = sample_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3);
        bad_magic.nld1_proof_bytes = b"BAD0-corrupted".to_vec();
        assert_eq!(
            admit_npkg_v3_crypto_bundle(&bad_magic, &verifier, LEAN_DIGEST),
            Err(molten_core::fabric_transport::HybridPqIssue::InvalidProofMagic)
        );

        let reject_verifier = TestLeanVerifier(TestReplayBehavior::Reject);
        let valid = sample_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3);
        assert_eq!(
            admit_npkg_v3_crypto_bundle(&valid, &reject_verifier, LEAN_DIGEST),
            Err(molten_core::fabric_transport::HybridPqIssue::Nld1ReplayFailed)
        );

        let admitted =
            admit_npkg_v3_crypto_bundle(&valid, &verifier, LEAN_DIGEST).expect("valid fat npkg v3 bundle should admit");
        assert_eq!(admitted.replay_elapsed_us(), 1_450);
    }

    // r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    #[test]
    fn hybrid_pq_negotiator_derives_matching_directional_keys_and_blocks_downgrade_and_lms_rollback() {
        let verifier = TestLeanVerifier(TestReplayBehavior::Verified { elapsed_us: 1_200 });
        let admitted = admit_npkg_v3_crypto_bundle(
            &sample_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3),
            &verifier,
            LEAN_DIGEST,
        )
        .expect("bundle admits");
        let port = TestOnlyStubHybridPqPort {
            x25519_secret: [0x33; 32],
            ml_kem_secret: [0x77; 32],
            signature_behavior: TestSignatureBehavior::AcceptBoth,
        };

        let mut initiator = HybridPqSessionNegotiator::new(admitted.clone());
        let mut responder = HybridPqSessionNegotiator::new(admitted.clone());
        let exchange_1 = sample_exchange(&admitted, 10).expect("sample exchange 1");

        let init_session =
            initiator.establish_session(&port, &exchange_1, true).expect("initiator session should establish");
        let resp_session =
            responder.establish_session(&port, &exchange_1, false).expect("responder session should establish");

        assert_eq!(init_session.tx_key, resp_session.rx_key);
        assert_eq!(init_session.rx_key, resp_session.tx_key);
        assert_eq!(format!("{:?}", init_session.tx_key), "RedactedSessionKey32([REDACTED])");

        // Replaying same LMS/HSS leaf index MUST fail closed (rollback protection).
        assert_eq!(
            initiator.establish_session(&port, &exchange_1, true),
            Err(molten_core::fabric_transport::HybridPqIssue::LmsHssLeafRollbackDetected)
        );

        // Downgrade offer MUST fail closed.
        let mut downgrade = sample_exchange(&admitted, 11).expect("downgrade exchange");
        downgrade.offered_suite_id = "molten.transport.classical.x25519-only.v1".to_owned();
        assert_eq!(
            initiator.establish_session(&port, &downgrade, true),
            Err(molten_core::fabric_transport::HybridPqIssue::ClassicalOrDowngradeSuiteRejected)
        );

        // Failed ML-DSA-87 signature MUST fail closed.
        let bad_sig_port = TestOnlyStubHybridPqPort {
            x25519_secret: [0x33; 32],
            ml_kem_secret: [0x77; 32],
            signature_behavior: TestSignatureBehavior::RejectMlDsa87,
        };
        let exchange_2 = sample_exchange(&admitted, 12).expect("sample exchange 2");
        assert_eq!(
            initiator.establish_session(&bad_sig_port, &exchange_2, true),
            Err(molten_core::fabric_transport::HybridPqIssue::MlDsa87VerificationFailed)
        );

        // Failed LMS/HSS signature MUST fail closed.
        let bad_lms_port = TestOnlyStubHybridPqPort {
            x25519_secret: [0x33; 32],
            ml_kem_secret: [0x77; 32],
            signature_behavior: TestSignatureBehavior::RejectLmsHss,
        };
        assert_eq!(
            initiator.establish_session(&bad_lms_port, &exchange_2, true),
            Err(molten_core::fabric_transport::HybridPqIssue::LmsHssVerificationFailed)
        );

        // Substituted signature witness for different wire bytes MUST fail closed.
        let mismatched_port = TestOnlyStubHybridPqPort {
            x25519_secret: [0x33; 32],
            ml_kem_secret: [0x77; 32],
            signature_behavior: TestSignatureBehavior::MismatchMlDsa87Bytes,
        };
        assert_eq!(
            initiator.establish_session(&mismatched_port, &exchange_2, true),
            Err(molten_core::fabric_transport::HybridPqIssue::MlDsa87VerificationFailed)
        );
    }

    #[derive(Default)]
    struct TestPersistentLmsStore(std::collections::BTreeMap<String, u64>);

    impl LmsLeafStateStorePort for TestPersistentLmsStore {
        fn load_high_water(
            &self,
            anchor_id: &str,
        ) -> Result<Option<u64>, molten_core::fabric_transport::HybridPqIssue> {
            Ok(self.0.get(anchor_id).copied())
        }

        fn persist_high_water(
            &mut self,
            anchor_id: &str,
            leaf_index: u64,
        ) -> Result<(), molten_core::fabric_transport::HybridPqIssue> {
            self.0.insert(anchor_id.to_owned(), leaf_index);
            Ok(())
        }
    }

    // r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    #[test]
    fn persistent_lms_store_blocks_leaf_rollback_across_negotiator_restart() {
        let verifier = TestLeanVerifier(TestReplayBehavior::Verified { elapsed_us: 1_100 });
        let admitted = admit_npkg_v3_crypto_bundle(
            &sample_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3),
            &verifier,
            LEAN_DIGEST,
        )
        .expect("bundle admits");
        let port = TestOnlyStubHybridPqPort {
            x25519_secret: [0x33; 32],
            ml_kem_secret: [0x77; 32],
            signature_behavior: TestSignatureBehavior::AcceptBoth,
        };
        let mut store = TestPersistentLmsStore::default();
        let exchange_10 = sample_exchange(&admitted, 10).expect("sample exchange 10");

        let mut before_restart = HybridPqSessionNegotiator::new(admitted.clone());
        before_restart
            .establish_session_with_lms_store(&port, &mut store, &exchange_10, true)
            .expect("first session with persistent LMS store admits");

        // Fresh negotiator simulating process restart MUST still reject replayed leaf 10.
        let mut after_restart = HybridPqSessionNegotiator::new(admitted);
        assert_eq!(
            after_restart.establish_session_with_lms_store(&port, &mut store, &exchange_10, true),
            Err(molten_core::fabric_transport::HybridPqIssue::LmsHssLeafRollbackDetected)
        );
    }
}
