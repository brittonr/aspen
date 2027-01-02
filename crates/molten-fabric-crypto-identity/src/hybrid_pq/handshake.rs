//! Hybrid PQ session negotiator and monotonic `LMS/HSS` leaf high-water tracker.

const MAX_LMS_TRACKED_ANCHORS: usize = 4_096;

struct KeyDerivationInput<'a> {
    exchange: &'a super::types::HybridPqPeerWireExchange,
    x25519_secret: &'a super::intake::RedactedSessionKey32,
    ml_kem_secret: &'a super::intake::RedactedSessionKey32,
    transcript_ref: &'a str,
    is_initiator: bool,
}

/// Negotiates `molten.transport.hybrid-pq.x25519-mlkem1024-mldsa87-lmshss.v1` sessions and
/// tracks monotonic non-rollback `LMS/HSS` leaf counters per root trust anchor (in-memory, with
/// optional durable [`super::types::LmsLeafStateStorePort`] persistence across restarts).
#[derive(Debug, Clone)]
pub struct HybridPqSessionNegotiator {
    admitted_bundle: super::intake::AdmittedNpkgV3KeyBundle,
    lms_leaf_high_water: std::collections::BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PeerRole {
    Initiator,
    Responder,
}

impl HybridPqSessionNegotiator {
    #[must_use]
    pub const fn new(admitted_bundle: super::intake::AdmittedNpkgV3KeyBundle) -> Self {
        Self {
            admitted_bundle,
            lms_leaf_high_water: std::collections::BTreeMap::new(),
        }
    }

    #[must_use]
    pub const fn admitted_bundle(&self) -> &super::intake::AdmittedNpkgV3KeyBundle {
        &self.admitted_bundle
    }

    /// Establish a hybrid PQ session on `molten/mesh-pool/2` using in-memory `LMS/HSS` tracking
    /// (resets on restart; see
    /// [`HybridPqNonClaim::InMemoryLmsHighWaterResetsOnRestartWithoutPersistentStore`]).
    // r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    pub fn establish_session(
        &mut self,
        crypto_port: &dyn super::types::HybridPqCryptoPort,
        exchange: &super::types::HybridPqPeerWireExchange,
        role: PeerRole,
    ) -> Result<super::types::HybridPqEstablishedSession, molten_core::fabric_transport::HybridPqIssue> {
        self.establish_session_inner(crypto_port, None, exchange, matches!(role, PeerRole::Initiator))
    }

    /// Establish a hybrid PQ session backed by a durable [`super::types::LmsLeafStateStorePort`]
    /// so `LMS/HSS` monotonic leaf non-rollback enforcement survives process restarts.
    // r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
    pub fn establish_session_with_lms_store(
        &mut self,
        crypto_port: &dyn super::types::HybridPqCryptoPort,
        lms_store: &mut dyn super::types::LmsLeafStateStorePort,
        exchange: &super::types::HybridPqPeerWireExchange,
        role: PeerRole,
    ) -> Result<super::types::HybridPqEstablishedSession, molten_core::fabric_transport::HybridPqIssue> {
        self.establish_session_inner(crypto_port, Some(lms_store), exchange, matches!(role, PeerRole::Initiator))
    }

    fn establish_session_inner(
        &mut self,
        crypto_port: &dyn super::types::HybridPqCryptoPort,
        lms_store: Option<&mut dyn super::types::LmsLeafStateStorePort>,
        exchange: &super::types::HybridPqPeerWireExchange,
        is_initiator: bool,
    ) -> Result<super::types::HybridPqEstablishedSession, molten_core::fabric_transport::HybridPqIssue> {
        molten_core::fabric_transport::validate_hybrid_pq_suite_id(&exchange.offered_suite_id)?;
        let transcript_ref = compute_transcript(exchange, &self.admitted_bundle.descriptor().proof_digest_ref)?;
        let secrets = crypto_port.decapsulate_and_verify(&self.admitted_bundle, exchange, &transcript_ref)?;
        verify_signature_digests(exchange, &secrets.verified_signatures)?;

        let persisted_prev = match lms_store.as_deref() {
            Some(store) => store.load_high_water(&exchange.lms_hss_root_anchor_id)?,
            None => None,
        };
        let offer = self.build_handshake_offer(super::types::OfferBuildContext {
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

        let (tx_key, rx_key) = self.derive_directional_keys(KeyDerivationInput {
            exchange,
            x25519_secret: &secrets.x25519_shared_secret,
            ml_kem_secret: &secrets.ml_kem_1024_shared_secret,
            transcript_ref: &transcript_ref,
            is_initiator,
        })?;
        if let Some(store) = lms_store {
            store.persist_high_water(&exchange.lms_hss_root_anchor_id, exchange.lms_hss_leaf_index)?;
        }
        self.record_lms_leaf_high_water(&exchange.lms_hss_root_anchor_id, exchange.lms_hss_leaf_index)?;
        debug_assert!(!transcript_ref.is_empty());
        debug_assert_eq!(
            self.lms_leaf_high_water.get(&exchange.lms_hss_root_anchor_id),
            Some(&exchange.lms_hss_leaf_index)
        );

        Ok(super::types::HybridPqEstablishedSession {
            receipt,
            tx_key,
            rx_key,
            non_claims: molten_core::fabric_transport::HYBRID_PQ_NON_CLAIMS.to_vec(),
        })
    }

    fn derive_directional_keys(
        &self,
        input: KeyDerivationInput<'_>,
    ) -> Result<
        (super::intake::RedactedSessionKey32, super::intake::RedactedSessionKey32),
        molten_core::fabric_transport::HybridPqIssue,
    > {
        let master = super::intake::RedactedSessionKey32::from_bytes(
            molten_core::fabric_transport::derive_hybrid_pq_session_key(
                &molten_core::fabric_transport::HybridPqSessionKeyInput {
                    x25519_shared_secret: input.x25519_secret.as_bytes(),
                    ml_kem_1024_shared_secret: input.ml_kem_secret.as_bytes(),
                    local_endpoint_id: &input.exchange.initiator_endpoint_id,
                    remote_endpoint_id: &input.exchange.responder_endpoint_id,
                    protocol_alpn: molten_core::fabric_transport::HYBRID_PQ_REQUIRED_ALPN,
                    protocol_version: input.exchange.protocol_version,
                    transcript_ref: input.transcript_ref,
                    bundle_proof_ref: &self.admitted_bundle.descriptor().proof_digest_ref,
                },
            )?,
        );
        let role = if input.is_initiator {
            molten_core::fabric_transport::HandshakeRole::Initiator
        } else {
            molten_core::fabric_transport::HandshakeRole::Responder
        };
        let (tx_bytes, rx_bytes) =
            molten_core::fabric_transport::derive_directional_hybrid_pq_keys(master.as_bytes(), role);
        debug_assert_ne!(tx_bytes, rx_bytes);
        debug_assert_ne!(tx_bytes, *master.as_bytes());
        Ok((
            super::intake::RedactedSessionKey32::from_bytes(tx_bytes),
            super::intake::RedactedSessionKey32::from_bytes(rx_bytes),
        ))
    }

    fn build_handshake_offer(
        &self,
        ctx: super::types::OfferBuildContext<'_>,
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
        debug_assert!(!ctx.transcript_ref.is_empty());
        debug_assert_eq!(previous_leaf.is_some(), mem_prev.is_some() || ctx.persisted_prev.is_some());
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

fn compute_transcript(
    exchange: &super::types::HybridPqPeerWireExchange,
    bundle_proof_ref: &str,
) -> Result<String, molten_core::fabric_transport::HybridPqIssue> {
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
}

fn verify_signature_digests(
    exchange: &super::types::HybridPqPeerWireExchange,
    verified_signatures: &super::types::VerifiedHybridPqSignatures,
) -> Result<(), molten_core::fabric_transport::HybridPqIssue> {
    let expected_mldsa_digest =
        molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&exchange.ml_dsa_87_peer_signature);
    if verified_signatures.ml_dsa_87_sig_digest_ref() != expected_mldsa_digest {
        return Err(molten_core::fabric_transport::HybridPqIssue::MlDsa87VerificationFailed);
    }
    let expected_lms_digest =
        molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&exchange.lms_hss_root_signature);
    if verified_signatures.lms_hss_sig_digest_ref() != expected_lms_digest {
        return Err(molten_core::fabric_transport::HybridPqIssue::LmsHssVerificationFailed);
    }
    Ok(())
}
