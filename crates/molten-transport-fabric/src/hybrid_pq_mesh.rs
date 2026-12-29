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
use molten_core::fabric_transport::TARGET_NLD1_REPLAY_BUDGET_US;
use molten_core::fabric_transport::compute_hybrid_pq_transcript_ref;
use molten_core::fabric_transport::compute_npkg_v3_blake3_ref;
use molten_core::fabric_transport::derive_directional_hybrid_pq_keys;
use molten_core::fabric_transport::derive_hybrid_pq_session_key;
use molten_core::fabric_transport::validate_hybrid_pq_handshake;
use molten_core::fabric_transport::validate_npkg_v3_crypto_bundle;
use molten_preserves_core::identity::domain_ref;

/// Canonical schema tag for hybrid PQ mesh handshake denial receipts.
pub const HYBRID_PQ_DENIAL_RECEIPT_SCHEMA: &str = "molten.transport.hybrid-pq-denial-receipt.v1";

const NLD1_MAGIC_BYTES: &[u8; 4] = b"NLD1";
const HYBRID_PQ_DENIAL_DOMAIN: &str = "molten.transport.hybrid-pq-denial-receipt.v1";
const MAX_TRACKED_LMS_ANCHORS: usize = 4_096;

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
    pub descriptor: NpkgV3BundleDescriptor,
    pub bundle_bytes: Vec<u8>,
    pub nld1_proof_bytes: Vec<u8>,
}

/// Result returned by an in-process `#![no_std]` `NoStdLeanKernel` (`NLD1`) replay port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshNld1ReplayResult {
    pub is_verified: bool,
    pub elapsed_us: u64,
}

/// Port for in-process `#![no_std]` `NoStdLeanKernel` (`NLD1`) proof replay.
pub trait MeshNld1VerifierPort {
    fn replay_nld1_proof(
        &self,
        bundle_bytes: &[u8],
        nld1_proof_bytes: &[u8],
        expected_lean_kernel_digest_ref: &str,
    ) -> MeshNld1ReplayResult;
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

/// Typed proof binding verified `ML-DSA-87` peer and `LMS/HSS` root signature digests (replaces
/// raw caller-asserted booleans; signature verification failures MUST return `Err(HybridPqIssue)`
/// directly from [`MeshHybridPqCryptoPort::decapsulate_and_verify`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedHybridPqSignatures {
    ml_dsa_87_sig_digest_ref: String,
    lms_hss_sig_digest_ref: String,
}

impl VerifiedHybridPqSignatures {
    /// Construct a typed signature verification proof bound to the exact wire signature bytes
    /// verified by the `.npkg v3` crypto port.
    ///
    /// # Errors
    /// Returns [`HybridPqIssue::MalformedMlDsa87Signature`] or
    /// [`HybridPqIssue::MalformedLmsHssSignature`] if either signature slice is empty.
    pub fn from_verified_bytes(ml_dsa_87_signature: &[u8], lms_hss_signature: &[u8]) -> Result<Self, HybridPqIssue> {
        if ml_dsa_87_signature.is_empty() {
            return Err(HybridPqIssue::MalformedMlDsa87Signature);
        }
        if lms_hss_signature.is_empty() {
            return Err(HybridPqIssue::MalformedLmsHssSignature);
        }
        Ok(Self {
            ml_dsa_87_sig_digest_ref: compute_npkg_v3_blake3_ref(ml_dsa_87_signature),
            lms_hss_sig_digest_ref: compute_npkg_v3_blake3_ref(lms_hss_signature),
        })
    }

    #[must_use]
    pub fn ml_dsa_87_sig_digest_ref(&self) -> &str {
        &self.ml_dsa_87_sig_digest_ref
    }

    #[must_use]
    pub fn lms_hss_sig_digest_ref(&self) -> &str {
        &self.lms_hss_sig_digest_ref
    }
}

/// Externally verified PQ KEM shared secrets and typed signature proof supplied by an admitted
/// `.npkg v3` crypto provider.
pub struct MeshVerifiedPqSecrets {
    pub x25519_shared_secret: RedactedMeshKey32,
    pub ml_kem_1024_shared_secret: RedactedMeshKey32,
    pub verified_signatures: VerifiedHybridPqSignatures,
}

/// Cryptographic execution port backed by an admitted fat `.npkg v3` bundle.
pub trait MeshHybridPqCryptoPort {
    fn decapsulate_and_verify(
        &self,
        admitted_bundle: &NpkgV3BundleDescriptor,
        exchange: &MeshHybridPqWireExchange,
        computed_transcript_ref: &str,
    ) -> Result<MeshVerifiedPqSecrets, HybridPqIssue>;
}

/// Canonical Preserves hybrid PQ handshake admission result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedMeshHybridPqSession {
    pub receipt: HybridPqHandshakeReceipt,
    pub receipt_value: preserves::IOValue,
    pub tx_key: RedactedMeshKey32,
    pub rx_key: RedactedMeshKey32,
    pub replay_within_target_1500us: bool,
}

/// Canonical Preserves denial receipt for a rejected `.npkg v3` bundle or hybrid PQ handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridPqDenialReceipt {
    pub issue: HybridPqIssue,
    pub detail: String,
    pub receipt_ref: String,
    pub value: preserves::IOValue,
}

/// Fail-closed `.npkg v3` hybrid PQ session gate wired onto `IrohPeerMesh` (`molten/mesh-pool/2`).
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
#[derive(Debug, Clone)]
pub struct HybridPqMeshSessionGate {
    admitted_bundle: NpkgV3BundleDescriptor,
    expected_lean_kernel_digest_ref: String,
    lms_leaf_high_water: BTreeMap<String, u64>,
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
        if envelope.descriptor.artifact_kind == BundleArtifactKind::UnpkgUnproved {
            return Err(Box::new(build_hybrid_pq_denial(
                HybridPqIssue::UnprovedUnpkgRejected,
                "unproved .unpkg bundle is forbidden on molten/mesh-pool/2",
            )));
        }
        if envelope.bundle_bytes.is_empty()
            || compute_npkg_v3_blake3_ref(&envelope.bundle_bytes) != envelope.descriptor.bundle_digest_ref
        {
            return Err(Box::new(build_hybrid_pq_denial(
                HybridPqIssue::InvalidBundleDigest,
                "bundle bytes digest does not match descriptor bundle_digest_ref",
            )));
        }
        if !envelope.nld1_proof_bytes.starts_with(NLD1_MAGIC_BYTES) {
            return Err(Box::new(build_hybrid_pq_denial(
                HybridPqIssue::InvalidProofMagic,
                "proof stream must begin with NLD1 magic",
            )));
        }
        if compute_npkg_v3_blake3_ref(&envelope.nld1_proof_bytes) != envelope.descriptor.proof_digest_ref {
            return Err(Box::new(build_hybrid_pq_denial(
                HybridPqIssue::InvalidProofDigest,
                "NLD1 proof bytes digest does not match descriptor proof_digest_ref",
            )));
        }

        let replay = verifier.replay_nld1_proof(
            &envelope.bundle_bytes,
            &envelope.nld1_proof_bytes,
            expected_lean_kernel_digest_ref,
        );
        let mut verified_descriptor = envelope.descriptor.clone();
        verified_descriptor.is_nld1_replay_verified = replay.is_verified;
        verified_descriptor.replay_elapsed_us = replay.elapsed_us;
        validate_npkg_v3_crypto_bundle(&verified_descriptor, expected_lean_kernel_digest_ref)
            .map_err(|issue| Box::new(build_hybrid_pq_denial(issue, issue.code())))?;

        Ok(Self {
            admitted_bundle: verified_descriptor,
            expected_lean_kernel_digest_ref: expected_lean_kernel_digest_ref.to_owned(),
            lms_leaf_high_water: BTreeMap::new(),
        })
    }

    #[must_use]
    pub const fn admitted_bundle(&self) -> &NpkgV3BundleDescriptor {
        &self.admitted_bundle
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
        is_initiator: bool,
    ) -> Result<AdmittedMeshHybridPqSession, Box<HybridPqDenialReceipt>> {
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
            bundle_proof_ref: &self.admitted_bundle.proof_digest_ref,
        })
        .map_err(|issue| Box::new(build_hybrid_pq_denial(issue, issue.code())))?;

        let secrets = crypto_port
            .decapsulate_and_verify(&self.admitted_bundle, exchange, &transcript_ref)
            .map_err(|issue| Box::new(build_hybrid_pq_denial(issue, issue.code())))?;

        let expected_mldsa_digest = compute_npkg_v3_blake3_ref(&exchange.ml_dsa_87_peer_signature);
        if secrets.verified_signatures.ml_dsa_87_sig_digest_ref() != expected_mldsa_digest {
            return Err(Box::new(build_hybrid_pq_denial(
                HybridPqIssue::MlDsa87VerificationFailed,
                "verified ML-DSA-87 proof digest does not match wire signature bytes",
            )));
        }
        let expected_lms_digest = compute_npkg_v3_blake3_ref(&exchange.lms_hss_root_signature);
        if secrets.verified_signatures.lms_hss_sig_digest_ref() != expected_lms_digest {
            return Err(Box::new(build_hybrid_pq_denial(
                HybridPqIssue::LmsHssVerificationFailed,
                "verified LMS/HSS proof digest does not match wire signature bytes",
            )));
        }

        let previous_leaf = self.lms_leaf_high_water.get(&exchange.lms_hss_root_anchor_id).copied();
        let (local_ep, remote_ep) = if is_initiator {
            (&exchange.initiator_endpoint_id, &exchange.responder_endpoint_id)
        } else {
            (&exchange.responder_endpoint_id, &exchange.initiator_endpoint_id)
        };
        let offer = HybridPqHandshakeOffer {
            suite_id: exchange.offered_suite_id.clone(),
            protocol_alpn: exchange.protocol_alpn.clone(),
            protocol_version: exchange.protocol_version,
            local_endpoint_id: local_ep.clone(),
            remote_endpoint_id: remote_ep.clone(),
            x25519_key_share_bytes: exchange.responder_x25519_public_key.len() as u64,
            ml_kem_1024_ciphertext_bytes: exchange.ml_kem_1024_ciphertext.len() as u64,
            ml_dsa_87_signature_bytes: exchange.ml_dsa_87_peer_signature.len() as u64,
            lms_hss_signature_bytes: exchange.lms_hss_root_signature.len() as u64,
            is_ml_dsa_87_verified: true,
            is_lms_hss_verified: true,
            lms_hss_leaf_index: exchange.lms_hss_leaf_index,
            lms_hss_previous_leaf_index: previous_leaf,
            lms_hss_max_leaves: exchange.lms_hss_max_leaves,
            local_transcript_ref: transcript_ref.clone(),
            remote_transcript_ref: exchange.remote_claimed_transcript_ref.clone(),
            bundle_proof_ref: self.admitted_bundle.proof_digest_ref.clone(),
        };

        let receipt =
            validate_hybrid_pq_handshake(&offer, &self.admitted_bundle, &self.expected_lean_kernel_digest_ref)
                .map_err(|issue| Box::new(build_hybrid_pq_denial(issue, issue.code())))?;

        let master = RedactedMeshKey32::from_bytes(
            derive_hybrid_pq_session_key(&HybridPqSessionKeyInput {
                x25519_shared_secret: secrets.x25519_shared_secret.as_bytes(),
                ml_kem_1024_shared_secret: secrets.ml_kem_1024_shared_secret.as_bytes(),
                local_endpoint_id: &exchange.initiator_endpoint_id,
                remote_endpoint_id: &exchange.responder_endpoint_id,
                protocol_alpn: HYBRID_PQ_REQUIRED_ALPN,
                protocol_version: exchange.protocol_version,
                transcript_ref: &transcript_ref,
                bundle_proof_ref: &self.admitted_bundle.proof_digest_ref,
            })
            .map_err(|issue| Box::new(build_hybrid_pq_denial(issue, issue.code())))?,
        );
        let (tx_bytes, rx_bytes) = derive_directional_hybrid_pq_keys(master.as_bytes(), is_initiator);

        if exchange.lms_hss_root_anchor_id.is_empty() {
            return Err(Box::new(build_hybrid_pq_denial(
                HybridPqIssue::InvalidEndpointIdentity,
                "lms_hss_root_anchor_id must not be empty",
            )));
        }
        if !self.lms_leaf_high_water.contains_key(&exchange.lms_hss_root_anchor_id)
            && self.lms_leaf_high_water.len() >= MAX_TRACKED_LMS_ANCHORS
        {
            return Err(Box::new(build_hybrid_pq_denial(
                HybridPqIssue::LmsHssStateExhausted,
                "tracked LMS anchor table capacity exhausted",
            )));
        }
        self.lms_leaf_high_water
            .insert(exchange.lms_hss_root_anchor_id.clone(), exchange.lms_hss_leaf_index);

        let receipt_value = project_hybrid_pq_handshake_receipt(&receipt);
        Ok(AdmittedMeshHybridPqSession {
            receipt,
            receipt_value,
            tx_key: RedactedMeshKey32::from_bytes(tx_bytes),
            rx_key: RedactedMeshKey32::from_bytes(rx_bytes),
            replay_within_target_1500us: self.admitted_bundle.replay_elapsed_us <= TARGET_NLD1_REPLAY_BUDGET_US,
        })
    }

    fn reject_non_canonical_suite_early(
        &self,
        exchange: &MeshHybridPqWireExchange,
    ) -> Result<(), Box<HybridPqDenialReceipt>> {
        if exchange.offered_suite_id == HYBRID_PQ_SUITE_ID {
            return Ok(());
        }
        let lower = exchange.offered_suite_id.to_ascii_lowercase();
        let issue = if lower.contains("classical")
            || lower.contains("x25519-only")
            || lower.contains("ed25519-only")
            || lower.contains("mlkem768")
            || lower.contains("ml-kem-768")
            || lower.contains("mlkem512")
            || lower.contains("ml-kem-512")
            || lower.contains("mldsa65")
            || lower.contains("ml-dsa-65")
        {
            HybridPqIssue::ClassicalOrDowngradeSuiteRejected
        } else {
            HybridPqIssue::UnknownSuiteRejected
        };
        Err(Box::new(build_hybrid_pq_denial(issue, issue.code())))
    }
}

/// Project a redacted [`HybridPqHandshakeReceipt`] into a canonical Preserves `IOValue` with
/// explicit [`HYBRID_PQ_NON_CLAIMS`] and zero secret key material.
#[must_use]
pub fn project_hybrid_pq_handshake_receipt(receipt: &HybridPqHandshakeReceipt) -> preserves::IOValue {
    let non_claims: Vec<preserves::IOValue> =
        HYBRID_PQ_NON_CLAIMS.iter().map(|nc| molten_preserves_shell::string(non_claim_str(*nc))).collect();
    molten_preserves_shell::record("hybrid-pq-handshake-receipt-v1", vec![
        molten_preserves_shell::string(&receipt.schema),
        kv("suite-id", molten_preserves_shell::string(&receipt.suite_id)),
        kv("alpn", molten_preserves_shell::string(&receipt.protocol_alpn)),
        kv("protocol-version", molten_preserves_shell::u64_value(u64::from(receipt.protocol_version))),
        kv("local-endpoint-id", molten_preserves_shell::string(&receipt.local_endpoint_id)),
        kv("remote-endpoint-id", molten_preserves_shell::string(&receipt.remote_endpoint_id)),
        kv("transcript-ref", molten_preserves_shell::string(&receipt.transcript_ref)),
        kv("bundle-digest-ref", molten_preserves_shell::string(&receipt.bundle_digest_ref)),
        kv("bundle-proof-ref", molten_preserves_shell::string(&receipt.bundle_proof_ref)),
        kv("receipt-ref", molten_preserves_shell::string(&receipt.receipt_ref)),
        kv("non-claims", molten_preserves_shell::sequence(non_claims)),
    ])
}

/// Build a canonical Preserves denial receipt for a rejected hybrid PQ bundle or handshake.
#[must_use]
pub fn build_hybrid_pq_denial(issue: HybridPqIssue, detail: &str) -> HybridPqDenialReceipt {
    let value = molten_preserves_shell::record("hybrid-pq-denial-receipt-v1", vec![
        molten_preserves_shell::string(HYBRID_PQ_DENIAL_RECEIPT_SCHEMA),
        kv("suite-id", molten_preserves_shell::string(HYBRID_PQ_SUITE_ID)),
        kv("issue-code", molten_preserves_shell::string(issue.code())),
        kv("detail", molten_preserves_shell::string(detail)),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value)
        .unwrap_or_else(|_| domain_ref(HYBRID_PQ_DENIAL_DOMAIN, issue.code().as_bytes()).into_string());
    HybridPqDenialReceipt {
        issue,
        detail: detail.to_owned(),
        receipt_ref,
        value,
    }
}

const fn non_claim_str(nc: HybridPqNonClaim) -> &'static str {
    match nc {
        HybridPqNonClaim::NoInCrateMlKem1024Implementation => "no-in-crate-ml-kem-1024",
        HybridPqNonClaim::NoInCrateMlDsa87Implementation => "no-in-crate-ml-dsa-87",
        HybridPqNonClaim::NoInCrateStatefulLmsHssSigning => "no-in-crate-stateful-lms-hss",
        HybridPqNonClaim::RequiresAdmittedNpkgV3CryptoPortForLiveCrypto => "requires-admitted-npkg-v3-crypto-port",
        HybridPqNonClaim::StatefulLmsHssRequiresPersistentMonotonicNonRollbackCounter => {
            "lms-hss-requires-persistent-monotonic-counter"
        }
        HybridPqNonClaim::InMemoryLmsHighWaterResetsOnRestartWithoutPersistentStore => {
            "in-memory-lms-high-water-resets-on-restart"
        }
    }
}

fn kv(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(label, vec![value])
}
