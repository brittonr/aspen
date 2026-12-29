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

use std::collections::BTreeMap;

use molten_core::fabric_transport::BundleArtifactKind;
use molten_core::fabric_transport::HYBRID_PQ_NON_CLAIMS;
use molten_core::fabric_transport::HYBRID_PQ_REQUIRED_ALPN;
use molten_core::fabric_transport::HYBRID_PQ_SUITE_ID;
use molten_core::fabric_transport::HybridPqHandshakeOffer;
use molten_core::fabric_transport::HybridPqHandshakeReceipt;
use molten_core::fabric_transport::HybridPqIssue;
use molten_core::fabric_transport::HybridPqNonClaim;
use molten_core::fabric_transport::HybridPqSessionKeyInput;
use molten_core::fabric_transport::HybridPqTranscriptInput;
use molten_core::fabric_transport::NpkgV3BundleDescriptor;
use molten_core::fabric_transport::compute_hybrid_pq_transcript_ref;
use molten_core::fabric_transport::compute_npkg_v3_blake3_ref;
use molten_core::fabric_transport::derive_directional_hybrid_pq_keys;
use molten_core::fabric_transport::derive_hybrid_pq_session_key;
use molten_core::fabric_transport::validate_hybrid_pq_handshake;
use molten_core::fabric_transport::validate_npkg_v3_crypto_bundle;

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
    pub descriptor: NpkgV3BundleDescriptor,
    pub bundle_bytes: Vec<u8>,
    pub nld1_proof_bytes: Vec<u8>,
}

/// Outcome returned by an in-process `#![no_std]` `NoStdLeanKernel` (`NLD1`) replay verifier port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nld1ReplayOutcome {
    pub is_verified: bool,
    pub elapsed_us: u64,
}

/// Port interface to the in-process `#![no_std]` `NoStdLeanKernel` (`NLD1`) proof replayer.
pub trait NoStdLeanKernelPort {
    fn replay_nld1_proof(
        &self,
        bundle_bytes: &[u8],
        nld1_proof_bytes: &[u8],
        expected_lean_kernel_digest_ref: &str,
    ) -> Nld1ReplayOutcome;
}

/// Proof-verified `.npkg v3` crypto bundle admitted for `IrohPeerMesh` hybrid PQ sessions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedNpkgV3CryptoBundle {
    descriptor: NpkgV3BundleDescriptor,
    expected_lean_kernel_digest_ref: String,
}

impl AdmittedNpkgV3CryptoBundle {
    #[must_use]
    pub const fn descriptor(&self) -> &NpkgV3BundleDescriptor {
        &self.descriptor
    }

    #[must_use]
    pub fn expected_lean_kernel_digest_ref(&self) -> &str {
        &self.expected_lean_kernel_digest_ref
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
) -> Result<AdmittedNpkgV3CryptoBundle, HybridPqIssue> {
    match envelope.descriptor.artifact_kind {
        BundleArtifactKind::UnpkgUnproved => return Err(HybridPqIssue::UnprovedUnpkgRejected),
        BundleArtifactKind::NpkgV3 => {}
    }
    if envelope.bundle_bytes.is_empty() {
        return Err(HybridPqIssue::InvalidBundleDigest);
    }
    if !envelope.nld1_proof_bytes.starts_with(NLD1_MAGIC_BYTES) {
        return Err(HybridPqIssue::InvalidProofMagic);
    }
    let observed_bundle_digest = compute_npkg_v3_blake3_ref(&envelope.bundle_bytes);
    if observed_bundle_digest != envelope.descriptor.bundle_digest_ref {
        return Err(HybridPqIssue::InvalidBundleDigest);
    }
    let observed_proof_digest = compute_npkg_v3_blake3_ref(&envelope.nld1_proof_bytes);
    if observed_proof_digest != envelope.descriptor.proof_digest_ref {
        return Err(HybridPqIssue::InvalidProofDigest);
    }

    let replay =
        verifier.replay_nld1_proof(&envelope.bundle_bytes, &envelope.nld1_proof_bytes, expected_lean_kernel_digest_ref);
    let mut verified_descriptor = envelope.descriptor.clone();
    verified_descriptor.is_nld1_replay_verified = replay.is_verified;
    verified_descriptor.replay_elapsed_us = replay.elapsed_us;
    validate_npkg_v3_crypto_bundle(&verified_descriptor, expected_lean_kernel_digest_ref)?;

    Ok(AdmittedNpkgV3CryptoBundle {
        descriptor: verified_descriptor,
        expected_lean_kernel_digest_ref: expected_lean_kernel_digest_ref.to_owned(),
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
pub struct VerifiedHybridPqSecrets {
    pub x25519_shared_secret: RedactedSessionKey32,
    pub ml_kem_1024_shared_secret: RedactedSessionKey32,
    pub is_ml_dsa_87_verified: bool,
    pub is_lms_hss_verified: bool,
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
    ) -> Result<VerifiedHybridPqSecrets, HybridPqIssue>;
}

/// Established hybrid PQ session with redacted traffic keys and canonical handshake receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridPqEstablishedSession {
    pub receipt: HybridPqHandshakeReceipt,
    pub tx_key: RedactedSessionKey32,
    pub rx_key: RedactedSessionKey32,
    pub non_claims: Vec<HybridPqNonClaim>,
}

struct OfferBuildContext<'a> {
    exchange: &'a HybridPqPeerWireExchange,
    secrets: &'a VerifiedHybridPqSecrets,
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
    fn load_high_water(&self, anchor_id: &str) -> Result<Option<u64>, HybridPqIssue>;
    fn persist_high_water(&mut self, anchor_id: &str, leaf_index: u64) -> Result<(), HybridPqIssue>;
}

/// Negotiates `molten.transport.hybrid-pq.x25519-mlkem1024-mldsa87-lmshss.v1` sessions and
/// tracks monotonic non-rollback `LMS/HSS` leaf counters per root trust anchor (in-memory, with
/// optional durable [`LmsLeafStateStorePort`] persistence across restarts).
#[derive(Debug, Clone)]
pub struct HybridPqSessionNegotiator {
    admitted_bundle: AdmittedNpkgV3CryptoBundle,
    lms_leaf_high_water: BTreeMap<String, u64>,
}

impl HybridPqSessionNegotiator {
    #[must_use]
    pub const fn new(admitted_bundle: AdmittedNpkgV3CryptoBundle) -> Self {
        Self {
            admitted_bundle,
            lms_leaf_high_water: BTreeMap::new(),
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
    ) -> Result<HybridPqEstablishedSession, HybridPqIssue> {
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
    ) -> Result<HybridPqEstablishedSession, HybridPqIssue> {
        self.establish_session_inner(crypto_port, Some(lms_store), exchange, is_initiator)
    }

    fn establish_session_inner(
        &mut self,
        crypto_port: &dyn HybridPqCryptoPort,
        lms_store: Option<&mut dyn LmsLeafStateStorePort>,
        exchange: &HybridPqPeerWireExchange,
        is_initiator: bool,
    ) -> Result<HybridPqEstablishedSession, HybridPqIssue> {
        self.reject_non_canonical_suite_early(exchange)?;
        let transcript_ref = compute_hybrid_pq_transcript_ref(&HybridPqTranscriptInput {
            suite_id: &exchange.offered_suite_id,
            protocol_alpn: &exchange.protocol_alpn,
            protocol_version: exchange.protocol_version,
            initiator_endpoint_id: &exchange.initiator_endpoint_id,
            responder_endpoint_id: &exchange.responder_endpoint_id,
            initiator_x25519_public_key: &exchange.initiator_x25519_public_key,
            responder_x25519_public_key: &exchange.responder_x25519_public_key,
            ml_kem_1024_ciphertext: &exchange.ml_kem_1024_ciphertext,
            bundle_proof_ref: &self.admitted_bundle.descriptor().proof_digest_ref,
        })?;

        let secrets = crypto_port.decapsulate_and_verify(&self.admitted_bundle, exchange, &transcript_ref)?;
        let persisted_prev = match lms_store.as_deref() {
            Some(store) => store.load_high_water(&exchange.lms_hss_root_anchor_id)?,
            None => None,
        };
        let offer = self.build_handshake_offer(&OfferBuildContext {
            exchange,
            secrets: &secrets,
            transcript_ref: &transcript_ref,
            is_initiator,
            persisted_prev,
        });
        let receipt = validate_hybrid_pq_handshake(
            &offer,
            self.admitted_bundle.descriptor(),
            self.admitted_bundle.expected_lean_kernel_digest_ref(),
        )?;

        let master = RedactedSessionKey32::from_bytes(derive_hybrid_pq_session_key(&HybridPqSessionKeyInput {
            x25519_shared_secret: secrets.x25519_shared_secret.as_bytes(),
            ml_kem_1024_shared_secret: secrets.ml_kem_1024_shared_secret.as_bytes(),
            local_endpoint_id: &exchange.initiator_endpoint_id,
            remote_endpoint_id: &exchange.responder_endpoint_id,
            protocol_alpn: HYBRID_PQ_REQUIRED_ALPN,
            protocol_version: exchange.protocol_version,
            transcript_ref: &transcript_ref,
            bundle_proof_ref: &self.admitted_bundle.descriptor().proof_digest_ref,
        })?);
        let (tx_bytes, rx_bytes) = derive_directional_hybrid_pq_keys(master.as_bytes(), is_initiator);
        if let Some(store) = lms_store {
            store.persist_high_water(&exchange.lms_hss_root_anchor_id, exchange.lms_hss_leaf_index)?;
        }
        self.record_lms_leaf_high_water(&exchange.lms_hss_root_anchor_id, exchange.lms_hss_leaf_index)?;

        Ok(HybridPqEstablishedSession {
            receipt,
            tx_key: RedactedSessionKey32::from_bytes(tx_bytes),
            rx_key: RedactedSessionKey32::from_bytes(rx_bytes),
            non_claims: HYBRID_PQ_NON_CLAIMS.to_vec(),
        })
    }

    fn reject_non_canonical_suite_early(&self, exchange: &HybridPqPeerWireExchange) -> Result<(), HybridPqIssue> {
        if exchange.offered_suite_id == HYBRID_PQ_SUITE_ID {
            return Ok(());
        }
        let probe = HybridPqHandshakeOffer {
            suite_id: exchange.offered_suite_id.clone(),
            protocol_alpn: exchange.protocol_alpn.clone(),
            protocol_version: exchange.protocol_version,
            local_endpoint_id: exchange.initiator_endpoint_id.clone(),
            remote_endpoint_id: exchange.responder_endpoint_id.clone(),
            x25519_key_share_bytes: exchange.initiator_x25519_public_key.len() as u64,
            ml_kem_1024_ciphertext_bytes: exchange.ml_kem_1024_ciphertext.len() as u64,
            ml_dsa_87_signature_bytes: exchange.ml_dsa_87_peer_signature.len() as u64,
            lms_hss_signature_bytes: exchange.lms_hss_root_signature.len() as u64,
            is_ml_dsa_87_verified: false,
            is_lms_hss_verified: false,
            lms_hss_leaf_index: exchange.lms_hss_leaf_index,
            lms_hss_previous_leaf_index: None,
            lms_hss_max_leaves: exchange.lms_hss_max_leaves,
            local_transcript_ref: exchange.remote_claimed_transcript_ref.clone(),
            remote_transcript_ref: exchange.remote_claimed_transcript_ref.clone(),
            bundle_proof_ref: self.admitted_bundle.descriptor().proof_digest_ref.clone(),
        };
        let _ = validate_hybrid_pq_handshake(
            &probe,
            self.admitted_bundle.descriptor(),
            self.admitted_bundle.expected_lean_kernel_digest_ref(),
        )?;
        Ok(())
    }

    fn build_handshake_offer(&self, ctx: &OfferBuildContext<'_>) -> HybridPqHandshakeOffer {
        let exchange = ctx.exchange;
        let secrets = ctx.secrets;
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
        HybridPqHandshakeOffer {
            suite_id: exchange.offered_suite_id.clone(),
            protocol_alpn: exchange.protocol_alpn.clone(),
            protocol_version: exchange.protocol_version,
            local_endpoint_id: local_ep.clone(),
            remote_endpoint_id: remote_ep.clone(),
            x25519_key_share_bytes: exchange.responder_x25519_public_key.len() as u64,
            ml_kem_1024_ciphertext_bytes: exchange.ml_kem_1024_ciphertext.len() as u64,
            ml_dsa_87_signature_bytes: exchange.ml_dsa_87_peer_signature.len() as u64,
            lms_hss_signature_bytes: exchange.lms_hss_root_signature.len() as u64,
            is_ml_dsa_87_verified: secrets.is_ml_dsa_87_verified,
            is_lms_hss_verified: secrets.is_lms_hss_verified,
            lms_hss_leaf_index: exchange.lms_hss_leaf_index,
            lms_hss_previous_leaf_index: previous_leaf,
            lms_hss_max_leaves: exchange.lms_hss_max_leaves,
            local_transcript_ref: ctx.transcript_ref.to_owned(),
            remote_transcript_ref: exchange.remote_claimed_transcript_ref.clone(),
            bundle_proof_ref: self.admitted_bundle.descriptor().proof_digest_ref.clone(),
        }
    }

    fn record_lms_leaf_high_water(&mut self, anchor_id: &str, leaf_index: u64) -> Result<(), HybridPqIssue> {
        if anchor_id.is_empty() {
            return Err(HybridPqIssue::InvalidEndpointIdentity);
        }
        if !self.lms_leaf_high_water.contains_key(anchor_id)
            && self.lms_leaf_high_water.len() >= MAX_LMS_TRACKED_ANCHORS
        {
            return Err(HybridPqIssue::LmsHssStateExhausted);
        }
        self.lms_leaf_high_water.insert(anchor_id.to_owned(), leaf_index);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use molten_core::fabric_transport::ML_DSA_87_SIGNATURE_BYTES;
    use molten_core::fabric_transport::ML_KEM_1024_CIPHERTEXT_BYTES;
    use molten_core::fabric_transport::NO_STD_LEAN_KERNEL_VERSION;
    use molten_core::fabric_transport::NPKG_V3_BUNDLE_SCHEMA;
    use molten_core::fabric_transport::NPKG_V3_PROOF_MAGIC;
    use molten_core::fabric_transport::TargetArchSlice;

    use super::*;

    const LEAN_DIGEST: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";

    struct TestLeanVerifier {
        is_verified: bool,
        elapsed_us: u64,
    }

    impl NoStdLeanKernelPort for TestLeanVerifier {
        fn replay_nld1_proof(
            &self,
            _bundle_bytes: &[u8],
            nld1_proof_bytes: &[u8],
            _expected_lean_kernel_digest_ref: &str,
        ) -> Nld1ReplayOutcome {
            Nld1ReplayOutcome {
                is_verified: self.is_verified && nld1_proof_bytes.starts_with(b"NLD1"),
                elapsed_us: self.elapsed_us,
            }
        }
    }

    /// Explicit test-only stub seam supplying fixed shared secrets & verification flags.
    /// Never used for production cryptography.
    struct TestOnlyStubHybridPqPort {
        x25519_secret: [u8; 32],
        ml_kem_secret: [u8; 32],
        is_ml_dsa_87_verified: bool,
        is_lms_hss_verified: bool,
    }

    impl HybridPqCryptoPort for TestOnlyStubHybridPqPort {
        fn decapsulate_and_verify(
            &self,
            _bundle: &AdmittedNpkgV3CryptoBundle,
            _exchange: &HybridPqPeerWireExchange,
            _computed_transcript_ref: &str,
        ) -> Result<VerifiedHybridPqSecrets, HybridPqIssue> {
            Ok(VerifiedHybridPqSecrets {
                x25519_shared_secret: RedactedSessionKey32::from_bytes(self.x25519_secret),
                ml_kem_1024_shared_secret: RedactedSessionKey32::from_bytes(self.ml_kem_secret),
                is_ml_dsa_87_verified: self.is_ml_dsa_87_verified,
                is_lms_hss_verified: self.is_lms_hss_verified,
            })
        }
    }

    fn sample_envelope(kind: BundleArtifactKind) -> NpkgV3BundleEnvelope {
        let bundle_bytes = b"fat-x86_64-aarch64-npkg-v3-crypto-payload".to_vec();
        let nld1_proof_bytes = b"NLD1-lean-4.35-deterministic-proof-stream".to_vec();
        NpkgV3BundleEnvelope {
            descriptor: NpkgV3BundleDescriptor {
                schema: NPKG_V3_BUNDLE_SCHEMA.to_owned(),
                artifact_kind: kind,
                bundle_digest_ref: compute_npkg_v3_blake3_ref(&bundle_bytes),
                proof_format_magic: NPKG_V3_PROOF_MAGIC.to_owned(),
                proof_digest_ref: compute_npkg_v3_blake3_ref(&nld1_proof_bytes),
                lean_kernel_version: NO_STD_LEAN_KERNEL_VERSION.to_owned(),
                lean_kernel_digest_ref: LEAN_DIGEST.to_owned(),
                arch_slices: vec![TargetArchSlice::X86_64, TargetArchSlice::Aarch64],
                proved_algorithms: vec!["ml-kem-1024".to_owned(), "ml-dsa-87".to_owned(), "lms-hss".to_owned()],
                replay_elapsed_us: 0,
                is_nld1_replay_verified: false,
            },
            bundle_bytes,
            nld1_proof_bytes,
        }
    }

    fn sample_exchange(bundle: &AdmittedNpkgV3CryptoBundle, leaf_index: u64) -> HybridPqPeerWireExchange {
        let init_x25519 = vec![0xA1; 32];
        let resp_x25519 = vec![0xB2; 32];
        let ct_len = usize::try_from(ML_KEM_1024_CIPHERTEXT_BYTES).expect("ciphertext length fits usize");
        let ct = vec![0xC3; ct_len];
        let transcript = compute_hybrid_pq_transcript_ref(&HybridPqTranscriptInput {
            suite_id: HYBRID_PQ_SUITE_ID,
            protocol_alpn: HYBRID_PQ_REQUIRED_ALPN,
            protocol_version: 2,
            initiator_endpoint_id: "node-alpha",
            responder_endpoint_id: "node-beta",
            initiator_x25519_public_key: &init_x25519,
            responder_x25519_public_key: &resp_x25519,
            ml_kem_1024_ciphertext: &ct,
            bundle_proof_ref: &bundle.descriptor().proof_digest_ref,
        })
        .expect("sample transcript should compute");

        HybridPqPeerWireExchange {
            offered_suite_id: HYBRID_PQ_SUITE_ID.to_owned(),
            protocol_alpn: HYBRID_PQ_REQUIRED_ALPN.to_owned(),
            protocol_version: 2,
            initiator_endpoint_id: "node-alpha".to_owned(),
            responder_endpoint_id: "node-beta".to_owned(),
            initiator_x25519_public_key: init_x25519,
            responder_x25519_public_key: resp_x25519,
            ml_kem_1024_ciphertext: ct,
            ml_dsa_87_peer_signature: vec![
                0xD4;
                usize::try_from(ML_DSA_87_SIGNATURE_BYTES).expect("sig length fits usize")
            ],
            lms_hss_root_anchor_id: "root-epoch-2026".to_owned(),
            lms_hss_root_signature: vec![0xE5; 2_048],
            lms_hss_leaf_index: leaf_index,
            lms_hss_max_leaves: 64,
            remote_claimed_transcript_ref: transcript,
        }
    }

    // r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    #[test]
    fn npkg_v3_admission_rejects_unpkg_and_corrupted_nld1_and_admits_valid_fat_bundle() {
        let verifier = TestLeanVerifier {
            is_verified: true,
            elapsed_us: 1_450,
        };
        let unpkg = sample_envelope(BundleArtifactKind::UnpkgUnproved);
        assert_eq!(
            admit_npkg_v3_crypto_bundle(&unpkg, &verifier, LEAN_DIGEST),
            Err(HybridPqIssue::UnprovedUnpkgRejected)
        );

        let mut bad_magic = sample_envelope(BundleArtifactKind::NpkgV3);
        bad_magic.nld1_proof_bytes = b"BAD0-corrupted".to_vec();
        assert_eq!(
            admit_npkg_v3_crypto_bundle(&bad_magic, &verifier, LEAN_DIGEST),
            Err(HybridPqIssue::InvalidProofMagic)
        );

        let valid = sample_envelope(BundleArtifactKind::NpkgV3);
        let admitted =
            admit_npkg_v3_crypto_bundle(&valid, &verifier, LEAN_DIGEST).expect("valid fat npkg v3 bundle should admit");
        assert_eq!(admitted.descriptor().replay_elapsed_us, 1_450);
    }

    // r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    #[test]
    fn hybrid_pq_negotiator_derives_matching_directional_keys_and_blocks_downgrade_and_lms_rollback() {
        let verifier = TestLeanVerifier {
            is_verified: true,
            elapsed_us: 1_200,
        };
        let admitted =
            admit_npkg_v3_crypto_bundle(&sample_envelope(BundleArtifactKind::NpkgV3), &verifier, LEAN_DIGEST)
                .expect("bundle admits");
        let port = TestOnlyStubHybridPqPort {
            x25519_secret: [0x33; 32],
            ml_kem_secret: [0x77; 32],
            is_ml_dsa_87_verified: true,
            is_lms_hss_verified: true,
        };

        let mut initiator = HybridPqSessionNegotiator::new(admitted.clone());
        let mut responder = HybridPqSessionNegotiator::new(admitted.clone());
        let exchange_1 = sample_exchange(&admitted, 10);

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
            Err(HybridPqIssue::LmsHssLeafRollbackDetected)
        );

        // Downgrade offer MUST fail closed.
        let mut downgrade = sample_exchange(&admitted, 11);
        downgrade.offered_suite_id = "molten.transport.classical.x25519-only.v1".to_owned();
        assert_eq!(
            initiator.establish_session(&port, &downgrade, true),
            Err(HybridPqIssue::ClassicalOrDowngradeSuiteRejected)
        );

        // Failed ML-DSA-87 signature MUST fail closed.
        let bad_sig_port = TestOnlyStubHybridPqPort {
            x25519_secret: [0x33; 32],
            ml_kem_secret: [0x77; 32],
            is_ml_dsa_87_verified: false,
            is_lms_hss_verified: true,
        };
        let exchange_2 = sample_exchange(&admitted, 12);
        assert_eq!(
            initiator.establish_session(&bad_sig_port, &exchange_2, true),
            Err(HybridPqIssue::MlDsa87VerificationFailed)
        );
    }

    #[derive(Default)]
    struct TestPersistentLmsStore(BTreeMap<String, u64>);

    impl LmsLeafStateStorePort for TestPersistentLmsStore {
        fn load_high_water(&self, anchor_id: &str) -> Result<Option<u64>, HybridPqIssue> {
            Ok(self.0.get(anchor_id).copied())
        }

        fn persist_high_water(&mut self, anchor_id: &str, leaf_index: u64) -> Result<(), HybridPqIssue> {
            self.0.insert(anchor_id.to_owned(), leaf_index);
            Ok(())
        }
    }

    // r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    #[test]
    fn persistent_lms_store_blocks_leaf_rollback_across_negotiator_restart() {
        let verifier = TestLeanVerifier {
            is_verified: true,
            elapsed_us: 1_100,
        };
        let admitted =
            admit_npkg_v3_crypto_bundle(&sample_envelope(BundleArtifactKind::NpkgV3), &verifier, LEAN_DIGEST)
                .expect("bundle admits");
        let port = TestOnlyStubHybridPqPort {
            x25519_secret: [0x33; 32],
            ml_kem_secret: [0x77; 32],
            is_ml_dsa_87_verified: true,
            is_lms_hss_verified: true,
        };
        let mut store = TestPersistentLmsStore::default();
        let exchange_10 = sample_exchange(&admitted, 10);

        let mut before_restart = HybridPqSessionNegotiator::new(admitted.clone());
        before_restart
            .establish_session_with_lms_store(&port, &mut store, &exchange_10, true)
            .expect("first session with persistent LMS store admits");

        // Fresh negotiator simulating process restart MUST still reject replayed leaf 10.
        let mut after_restart = HybridPqSessionNegotiator::new(admitted);
        assert_eq!(
            after_restart.establish_session_with_lms_store(&port, &mut store, &exchange_10, true),
            Err(HybridPqIssue::LmsHssLeafRollbackDetected)
        );
    }
}
