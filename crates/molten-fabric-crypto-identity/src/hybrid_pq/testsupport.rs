use molten_core::fabric_transport::HybridPqSignatureVerifierPort;

use super::*;

pub(super) const LEAN_DIGEST: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const ML_KEM_1024_CT_LEN: usize = 1_568;
const ML_DSA_87_SIG_LEN: usize = 4_627;

#[derive(Clone, Copy)]
#[octet::sealed_enum]
pub(super) enum TestReplayBehavior {
    Verified { elapsed_us: u64 },
    Reject,
}

pub(super) struct TestLeanVerifier(pub(super) TestReplayBehavior);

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
#[octet::sealed_enum]
pub(super) enum TestSignatureBehavior {
    AcceptBoth,
    RejectMlDsa87,
    RejectLmsHss,
    MismatchMlDsa87Bytes,
}

/// Explicit test-only stub seam supplying fixed shared secrets and typed verification behavior.
/// Never used for production cryptography.
pub(super) struct TestOnlyStubHybridPqPort {
    pub(super) x25519_secret: [u8; 32],
    pub(super) ml_kem_secret: [u8; 32],
    pub(super) signature_behavior: TestSignatureBehavior,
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
        bundle: &AdmittedNpkgV3KeyBundle,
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
        assert!(!computed_transcript_ref.is_empty());
        assert_eq!(ml_dsa_87_signature.len(), ML_DSA_87_SIG_LEN);
        Ok(VerifiedHybridPqSecrets {
            x25519_shared_secret: RedactedSessionKey32::from_bytes(self.x25519_secret),
            ml_kem_1024_shared_secret: RedactedSessionKey32::from_bytes(self.ml_kem_secret),
            verified_signatures,
        })
    }
}

#[derive(Default)]
pub(super) struct TestPersistentLmsStore(std::collections::BTreeMap<String, u64>);

impl LmsLeafStateStorePort for TestPersistentLmsStore {
    fn load_high_water(&self, anchor_id: &str) -> Result<Option<u64>, molten_core::fabric_transport::HybridPqIssue> {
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

pub(super) fn stub_port(signature_behavior: TestSignatureBehavior) -> TestOnlyStubHybridPqPort {
    TestOnlyStubHybridPqPort {
        x25519_secret: [0x33; 32],
        ml_kem_secret: [0x77; 32],
        signature_behavior,
    }
}

pub(super) fn sample_envelope(kind: molten_core::fabric_transport::BundleArtifactKind) -> NpkgV3BundleEnvelope {
    let bundle_bytes = b"fat-x86_64-aarch64-npkg-v3-crypto-payload".to_vec();
    let nld1_proof_bytes = b"NLD1-lean-4.35-deterministic-proof-stream".to_vec();
    assert!(!bundle_bytes.is_empty());
    assert!(nld1_proof_bytes.starts_with(b"NLD1"));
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

pub(super) fn sample_exchange(
    bundle: &AdmittedNpkgV3KeyBundle,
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

    assert_eq!(ct.len(), ML_KEM_1024_CT_LEN);
    assert!(!transcript.is_empty());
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
