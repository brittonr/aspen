//! Hybrid post-quantum (`X25519 + ML-KEM-1024 + ML-DSA-87 + LMS/HSS`) `.npkg v3` session gate
//! and canonical Preserves receipt projection for `IrohPeerMesh` (`molten/mesh-pool/2`).
//!
//! # Honest Cryptographic Non-Claims
//! `Cargo.lock` holds zero native `ml-kem`, `ml-dsa`, `lms-hss`, or `x25519-dalek` crates. This
//! transport gate enforces fat `x86_64`+`aarch64` `.npkg v3` `NoStdLeanKernel` (`NLD1`) replay
//! admission (~1.5 ms target, <= 5 ms hard ceiling), `.unpkg` rejection, classical / `ML-KEM-768`
//! downgrade refusal, `ML-DSA-87` / `LMS/HSS` verification & monotonic leaf non-rollback checks,
//! and real domain-separated BLAKE3 session key derivation (`aspen-mesh-hybrid-pq-v1`), delegating
//! native PQ KEM & signature execution to an admitted [`MeshHybridPqCryptoPort`].
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]

use molten_core::fabric_transport::Nld1BundleReplayVerifierPort;
pub use molten_core::fabric_transport::VerifiedHybridPqSignatures;
pub use molten_core::fabric_transport::VerifiedNpkgV3Bundle;

pub use crate::pqwire::*;

const NLD1_MAGIC_BYTES: &[u8; 4] = b"NLD1";
const MAX_TRACKED_LMS_ANCHORS: usize = 4_096;

struct MeshEnvelopeReplayAdapter<'a> {
    verifier: &'a dyn MeshNld1VerifierPort,
    bundle_bytes: &'a [u8],
    nld1_proof_bytes: &'a [u8],
}

impl Nld1BundleReplayVerifierPort for MeshEnvelopeReplayAdapter<'_> {
    fn verify_nld1_replay(
        &self,
        _bundle: &molten_core::fabric_transport::NpkgV3BundleDescriptor,
        expected_lean_kernel_digest_ref: &str,
    ) -> Result<u64, molten_core::fabric_transport::HybridPqIssue> {
        self.verifier
            .replay_nld1_proof(self.bundle_bytes, self.nld1_proof_bytes, expected_lean_kernel_digest_ref)
    }
}

/// Fail-closed `.npkg v3` hybrid PQ session gate wired onto `IrohPeerMesh` (`molten/mesh-pool/2`).
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
#[derive(Debug, Clone)]
pub struct HybridPqMeshSessionGate {
    admitted_bundle: VerifiedNpkgV3Bundle,
    lms_leaf_high_water: std::collections::BTreeMap<String, u64>,
}

impl HybridPqMeshSessionGate {
    /// Admit a fat `x86_64`+`aarch64` `.npkg v3` crypto bundle fail-closed via `NoStdLeanKernel`
    /// (`NLD1` replay), rejecting `.unpkg`, digest mismatches, bad `NLD1` magic, missing arch
    /// slices, or exceeded replay budgets.
    ///
    /// # Errors
    /// Returns [`HybridPqDenialReceipt`] carrying the exact [`HybridPqIssue`] variant.
    // r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    pub fn admit_bundle(
        envelope: &MeshNpkgV3BundleEnvelope,
        verifier: &dyn MeshNld1VerifierPort,
        expected_lean_kernel_digest_ref: &str,
    ) -> Result<Self, Box<HybridPqDenialReceipt>> {
        if envelope.descriptor.artifact_kind == molten_core::fabric_transport::BundleArtifactKind::UnpkgUnproved {
            return Err(Box::new(build_hybrid_pq_denial(
                molten_core::fabric_transport::HybridPqIssue::UnprovedUnpkgRejected,
                "unproved .unpkg bundle is forbidden on molten/mesh-pool/2",
            )));
        }
        if envelope.bundle_bytes.is_empty()
            || molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&envelope.bundle_bytes)
                != envelope.descriptor.bundle_digest_ref
        {
            return Err(Box::new(build_hybrid_pq_denial(
                molten_core::fabric_transport::HybridPqIssue::InvalidBundleDigest,
                "bundle bytes digest does not match descriptor bundle_digest_ref",
            )));
        }
        if !envelope.nld1_proof_bytes.starts_with(NLD1_MAGIC_BYTES) {
            return Err(Box::new(build_hybrid_pq_denial(
                molten_core::fabric_transport::HybridPqIssue::InvalidProofMagic,
                "proof stream must begin with NLD1 magic",
            )));
        }
        if molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&envelope.nld1_proof_bytes)
            != envelope.descriptor.proof_digest_ref
        {
            return Err(Box::new(build_hybrid_pq_denial(
                molten_core::fabric_transport::HybridPqIssue::InvalidProofDigest,
                "NLD1 proof bytes digest does not match descriptor proof_digest_ref",
            )));
        }

        let adapter = MeshEnvelopeReplayAdapter {
            verifier,
            bundle_bytes: &envelope.bundle_bytes,
            nld1_proof_bytes: &envelope.nld1_proof_bytes,
        };
        let admitted_bundle = molten_core::fabric_transport::validate_npkg_v3_crypto_bundle(
            &envelope.descriptor,
            expected_lean_kernel_digest_ref,
            &adapter,
        )
        .map_err(|issue| Box::new(build_hybrid_pq_denial(issue, issue.code())))?;
        debug_assert!(!envelope.bundle_bytes.is_empty());
        debug_assert!(envelope.nld1_proof_bytes.starts_with(NLD1_MAGIC_BYTES));

        Ok(Self {
            admitted_bundle,
            lms_leaf_high_water: std::collections::BTreeMap::new(),
        })
    }

    #[must_use]
    pub const fn verified_bundle(&self) -> &VerifiedNpkgV3Bundle {
        &self.admitted_bundle
    }

    #[must_use]
    pub const fn admitted_bundle(&self) -> &molten_core::fabric_transport::NpkgV3BundleDescriptor {
        self.admitted_bundle.descriptor()
    }

    /// Negotiate a hybrid PQ session on `molten/mesh-pool/2`, refusing classical / `ML-KEM-768`
    /// downgrades, failed `ML-DSA-87` / `LMS/HSS` verification, stateful `LMS/HSS` leaf rollback,
    /// and transcript mismatches fail-closed.
    ///
    /// # Errors
    /// Returns [`HybridPqDenialReceipt`] carrying the exact [`HybridPqIssue`] variant.
    // r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    pub fn establish_mesh_session(
        &mut self,
        crypto_port: &dyn MeshHybridPqCryptoPort,
        exchange: &MeshHybridPqWireExchange,
        role: PeerHandshakeRole,
    ) -> Result<AdmittedMeshHybridPqSession, Box<HybridPqDenialReceipt>> {
        molten_core::fabric_transport::validate_hybrid_pq_suite_id(&exchange.offered_suite_id)
            .map_err(|issue| Box::new(build_hybrid_pq_denial(issue, issue.code())))?;
        let bundle_proof_ref = &self.admitted_bundle.descriptor().proof_digest_ref;
        let transcript_ref = compute_exchange_transcript_ref(exchange, bundle_proof_ref)?;
        let secrets = crypto_port
            .decapsulate_and_verify(&self.admitted_bundle, exchange, &transcript_ref)
            .map_err(|issue| Box::new(build_hybrid_pq_denial(issue, issue.code())))?;
        let MeshVerifiedPqSecrets {
            x25519_shared_secret,
            ml_kem_1024_shared_secret,
            verified_signatures,
        } = secrets;
        verify_wire_signature_digests(exchange, &verified_signatures)?;

        let previous_leaf = self.lms_leaf_high_water.get(&exchange.lms_hss_root_anchor_id).copied();
        let (local_ep, remote_ep) = match role {
            PeerHandshakeRole::Initiator => (&exchange.initiator_endpoint_id, &exchange.responder_endpoint_id),
            PeerHandshakeRole::Responder => (&exchange.responder_endpoint_id, &exchange.initiator_endpoint_id),
        };
        let offer = molten_core::fabric_transport::HybridPqHandshakeOffer {
            suite_id: exchange.offered_suite_id.clone(),
            protocol_alpn: exchange.protocol_alpn.clone(),
            protocol_version: exchange.protocol_version,
            local_endpoint_id: local_ep.clone(),
            remote_endpoint_id: remote_ep.clone(),
            x25519_key_share_bytes: exchange.responder_x25519_public_key.len() as u64,
            ml_kem_1024_ciphertext_bytes: exchange.ml_kem_1024_ciphertext.len() as u64,
            verified_signatures,
            lms_hss_leaf_index: exchange.lms_hss_leaf_index,
            lms_hss_previous_leaf_index: previous_leaf,
            lms_hss_max_leaves: exchange.lms_hss_max_leaves,
            local_transcript_ref: transcript_ref.clone(),
            remote_transcript_ref: exchange.remote_claimed_transcript_ref.clone(),
            bundle_proof_ref: bundle_proof_ref.clone(),
        };

        let receipt = molten_core::fabric_transport::validate_hybrid_pq_handshake(&offer, &self.admitted_bundle)
            .map_err(|issue| Box::new(build_hybrid_pq_denial(issue, issue.code())))?;
        let (tx_key, rx_key) = derive_session_keys(
            exchange,
            (&x25519_shared_secret, &ml_kem_1024_shared_secret),
            SessionKeyRefs {
                transcript_ref: &transcript_ref,
                bundle_proof_ref,
            },
            matches!(role, PeerHandshakeRole::Initiator),
        )?;
        self.record_lms_leaf_high_water(exchange)?;

        let receipt_value = project_hybrid_pq_handshake_receipt(&receipt);
        debug_assert!(!transcript_ref.is_empty());
        debug_assert_eq!(
            self.lms_leaf_high_water.get(&exchange.lms_hss_root_anchor_id),
            Some(&exchange.lms_hss_leaf_index)
        );
        Ok(AdmittedMeshHybridPqSession {
            receipt,
            receipt_value,
            tx_key,
            rx_key,
            replay_within_target_1500us: self.admitted_bundle.within_target_replay_budget(),
        })
    }

    fn record_lms_leaf_high_water(
        &mut self,
        exchange: &MeshHybridPqWireExchange,
    ) -> Result<(), Box<HybridPqDenialReceipt>> {
        if exchange.lms_hss_root_anchor_id.is_empty() {
            return Err(Box::new(build_hybrid_pq_denial(
                molten_core::fabric_transport::HybridPqIssue::InvalidEndpointIdentity,
                "lms_hss_root_anchor_id must not be empty",
            )));
        }
        if !self.lms_leaf_high_water.contains_key(&exchange.lms_hss_root_anchor_id)
            && self.lms_leaf_high_water.len() >= MAX_TRACKED_LMS_ANCHORS
        {
            return Err(Box::new(build_hybrid_pq_denial(
                molten_core::fabric_transport::HybridPqIssue::LmsHssStateExhausted,
                "tracked LMS anchor table capacity exhausted",
            )));
        }
        self.lms_leaf_high_water
            .insert(exchange.lms_hss_root_anchor_id.clone(), exchange.lms_hss_leaf_index);
        Ok(())
    }
}

fn compute_exchange_transcript_ref(
    exchange: &MeshHybridPqWireExchange,
    bundle_proof_ref: &str,
) -> Result<String, Box<HybridPqDenialReceipt>> {
    molten_core::fabric_transport::compute_hybrid_pq_transcript_ref(
        &molten_core::fabric_transport::HybridPqTranscriptInput {
            suite_id: &exchange.offered_suite_id,
            protocol_alpn: &exchange.protocol_alpn,
            protocol_version: exchange.protocol_version,
            initiator_endpoint_id: &exchange.initiator_endpoint_id,
            responder_endpoint_id: &exchange.responder_endpoint_id,
            initiator_x25519_public_key: &exchange.initiator_x25519_public_key,
            responder_x25519_public_key: &exchange.responder_x25519_public_key,
            ml_kem_1024_ciphertext: &exchange.ml_kem_1024_ciphertext,
            bundle_proof_ref,
        },
    )
    .map_err(|issue| Box::new(build_hybrid_pq_denial(issue, issue.code())))
}

fn verify_wire_signature_digests(
    exchange: &MeshHybridPqWireExchange,
    verified: &VerifiedHybridPqSignatures,
) -> Result<(), Box<HybridPqDenialReceipt>> {
    let expected_mldsa_digest =
        molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&exchange.ml_dsa_87_peer_signature);
    if verified.ml_dsa_87_sig_digest_ref() != expected_mldsa_digest {
        return Err(Box::new(build_hybrid_pq_denial(
            molten_core::fabric_transport::HybridPqIssue::MlDsa87VerificationFailed,
            "verified ML-DSA-87 proof digest does not match wire signature bytes",
        )));
    }
    let expected_lms_digest =
        molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&exchange.lms_hss_root_signature);
    if verified.lms_hss_sig_digest_ref() != expected_lms_digest {
        return Err(Box::new(build_hybrid_pq_denial(
            molten_core::fabric_transport::HybridPqIssue::LmsHssVerificationFailed,
            "verified LMS/HSS proof digest does not match wire signature bytes",
        )));
    }
    Ok(())
}

struct SessionKeyRefs<'a> {
    transcript_ref: &'a str,
    bundle_proof_ref: &'a str,
}

fn derive_session_keys(
    exchange: &MeshHybridPqWireExchange,
    secrets: (&RedactedMeshKey32, &RedactedMeshKey32),
    refs: SessionKeyRefs<'_>,
    is_initiator: bool,
) -> Result<(RedactedMeshKey32, RedactedMeshKey32), Box<HybridPqDenialReceipt>> {
    let (x25519_shared_secret, ml_kem_1024_shared_secret) = secrets;
    let master = RedactedMeshKey32::from_bytes(
        molten_core::fabric_transport::derive_hybrid_pq_session_key(
            &molten_core::fabric_transport::HybridPqSessionKeyInput {
                x25519_shared_secret: x25519_shared_secret.as_bytes(),
                ml_kem_1024_shared_secret: ml_kem_1024_shared_secret.as_bytes(),
                local_endpoint_id: &exchange.initiator_endpoint_id,
                remote_endpoint_id: &exchange.responder_endpoint_id,
                protocol_alpn: molten_core::fabric_transport::HYBRID_PQ_REQUIRED_ALPN,
                protocol_version: exchange.protocol_version,
                transcript_ref: refs.transcript_ref,
                bundle_proof_ref: refs.bundle_proof_ref,
            },
        )
        .map_err(|issue| Box::new(build_hybrid_pq_denial(issue, issue.code())))?,
    );
    type Role = molten_core::fabric_transport::HandshakeRole;
    let role = if is_initiator { Role::Initiator } else { Role::Responder };
    let (tx_bytes, rx_bytes) =
        molten_core::fabric_transport::derive_directional_hybrid_pq_keys(master.as_bytes(), role);
    debug_assert_ne!(tx_bytes, rx_bytes);
    debug_assert!(!refs.transcript_ref.is_empty());
    Ok((RedactedMeshKey32::from_bytes(tx_bytes), RedactedMeshKey32::from_bytes(rx_bytes)))
}
