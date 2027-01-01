//! Unit tests for hybrid post-quantum `.npkg v3` admission, handshake validation, and KDF.

use alloc::string::ToString;

use super::*;

const LEAN_DIGEST: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BUNDLE_DIGEST: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const PROOF_DIGEST: &str = "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const OTHER_PROOF_DIGEST: &str = "blake3:1212121212121212121212121212121212121212121212121212121212121212";
const TRANSCRIPT_DIGEST: &str = "blake3:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const OTHER_TRANSCRIPT_DIGEST: &str = "blake3:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const ML_DSA_87_SIG_LEN: usize = 4_627;

struct StubNld1Verifier {
    elapsed_us: u64,
}

impl Nld1BundleReplayVerifierPort for StubNld1Verifier {
    fn verify_nld1_replay(
        &self,
        _bundle: &NpkgV3BundleDescriptor,
        _expected_lean_kernel_digest_ref: &str,
    ) -> Result<u64, HybridPqIssue> {
        Ok(self.elapsed_us)
    }
}

#[derive(Clone, Copy)]
#[octet::sealed_enum]
enum StubSigBehavior {
    AcceptBoth,
    RejectMlDsa87,
    RejectLmsHss,
}

struct StubSignatureVerifier(StubSigBehavior);

impl HybridPqSignatureVerifierPort for StubSignatureVerifier {
    fn verify_hybrid_pq_signatures(
        &self,
        _admitted_bundle: &VerifiedNpkgV3Bundle,
        _input: &HybridPqSignatureVerifyInput<'_>,
    ) -> Result<(), HybridPqIssue> {
        match self.0 {
            StubSigBehavior::AcceptBoth => Ok(()),
            StubSigBehavior::RejectMlDsa87 => Err(HybridPqIssue::MlDsa87VerificationFailed),
            StubSigBehavior::RejectLmsHss => Err(HybridPqIssue::LmsHssVerificationFailed),
        }
    }
}

fn valid_bundle_descriptor() -> NpkgV3BundleDescriptor {
    NpkgV3BundleDescriptor {
        schema: NPKG_V3_BUNDLE_SCHEMA.to_string(),
        artifact_kind: BundleArtifactKind::NpkgV3,
        bundle_digest_ref: BUNDLE_DIGEST.to_string(),
        proof_format_magic: NPKG_V3_PROOF_MAGIC.to_string(),
        proof_digest_ref: PROOF_DIGEST.to_string(),
        lean_kernel_version: NO_STD_LEAN_KERNEL_VERSION.to_string(),
        lean_kernel_digest_ref: LEAN_DIGEST.to_string(),
        arch_slices: alloc::vec![TargetArchSlice::X86_64, TargetArchSlice::Aarch64],
        proved_algorithms: alloc::vec![
            "ml-kem-1024".to_string(),
            "ml-dsa-87".to_string(),
            "lms-hss".to_string(),
        ],
    }
}

fn mint_verified_bundle() -> Result<VerifiedNpkgV3Bundle, HybridPqIssue> {
    validate_npkg_v3_crypto_bundle(&valid_bundle_descriptor(), LEAN_DIGEST, &StubNld1Verifier { elapsed_us: 1_420 })
}

fn mint_verified_signatures(
    bundle: &VerifiedNpkgV3Bundle,
    transcript_ref: &str,
) -> Result<VerifiedHybridPqSignatures, HybridPqIssue> {
    let ml_dsa_sig = alloc::vec![0xD4; ML_DSA_87_SIG_LEN];
    let lms_sig = alloc::vec![0xE5; 2_560];
    verify_hybrid_pq_signatures(
        bundle,
        &HybridPqSignatureVerifyInput {
            ml_dsa_87_signature: &ml_dsa_sig,
            lms_hss_signature: &lms_sig,
            transcript_ref,
            bundle_proof_ref: &bundle.descriptor().proof_digest_ref,
        },
        &StubSignatureVerifier(StubSigBehavior::AcceptBoth),
    )
}

fn valid_offer(verified_signatures: VerifiedHybridPqSignatures) -> HybridPqHandshakeOffer {
    HybridPqHandshakeOffer {
        suite_id: HYBRID_PQ_SUITE_ID.to_string(),
        protocol_alpn: HYBRID_PQ_REQUIRED_ALPN.to_string(),
        protocol_version: 2,
        local_endpoint_id: "peer-alpha-endpoint".to_string(),
        remote_endpoint_id: "peer-beta-endpoint".to_string(),
        x25519_key_share_bytes: X25519_KEY_SHARE_BYTES,
        ml_kem_1024_ciphertext_bytes: ML_KEM_1024_CIPHERTEXT_BYTES,
        verified_signatures,
        lms_hss_leaf_index: 5,
        lms_hss_previous_leaf_index: Some(4),
        lms_hss_max_leaves: 1_024,
        local_transcript_ref: TRANSCRIPT_DIGEST.to_string(),
        remote_transcript_ref: TRANSCRIPT_DIGEST.to_string(),
        bundle_proof_ref: PROOF_DIGEST.to_string(),
    }
}

fn assert_bundle_and_verifier_rejections(ok_nld1: &StubNld1Verifier, bundle: &VerifiedNpkgV3Bundle) {
    assert_eq!(
        validate_npkg_v3_crypto_bundle(&valid_bundle_descriptor(), LEAN_DIGEST, &UnwiredNld1BundleReplayVerifier),
        Err(HybridPqIssue::Nld1ReplayFailed)
    );

    let mut unpkg = valid_bundle_descriptor();
    unpkg.artifact_kind = BundleArtifactKind::UnpkgUnproved;
    assert_eq!(
        validate_npkg_v3_crypto_bundle(&unpkg, LEAN_DIGEST, ok_nld1),
        Err(HybridPqIssue::UnprovedUnpkgRejected)
    );

    let mut single_arch = valid_bundle_descriptor();
    single_arch.arch_slices = alloc::vec![TargetArchSlice::X86_64];
    assert_eq!(
        validate_npkg_v3_crypto_bundle(&single_arch, LEAN_DIGEST, ok_nld1),
        Err(HybridPqIssue::MissingArchSlice)
    );

    assert_eq!(
        validate_npkg_v3_crypto_bundle(&valid_bundle_descriptor(), LEAN_DIGEST, &StubNld1Verifier {
            elapsed_us: 5_001
        }),
        Err(HybridPqIssue::Nld1ReplayBudgetExceeded)
    );

    let ml_dsa_sig = alloc::vec![0xD4; ML_DSA_87_SIG_LEN];
    let lms_sig = alloc::vec![0xE5; 2_560];
    let sig_input = HybridPqSignatureVerifyInput {
        ml_dsa_87_signature: &ml_dsa_sig,
        lms_hss_signature: &lms_sig,
        transcript_ref: TRANSCRIPT_DIGEST,
        bundle_proof_ref: PROOF_DIGEST,
    };
    assert_eq!(
        verify_hybrid_pq_signatures(bundle, &sig_input, &UnwiredHybridPqSignatureVerifier),
        Err(HybridPqIssue::MlDsa87VerificationFailed)
    );
    assert_eq!(
        verify_hybrid_pq_signatures(bundle, &sig_input, &StubSignatureVerifier(StubSigBehavior::RejectMlDsa87)),
        Err(HybridPqIssue::MlDsa87VerificationFailed)
    );
    assert_eq!(
        verify_hybrid_pq_signatures(bundle, &sig_input, &StubSignatureVerifier(StubSigBehavior::RejectLmsHss)),
        Err(HybridPqIssue::LmsHssVerificationFailed)
    );
}

// r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
#[test]
fn hybrid_pq_handshake_admits_verified_npkg_v3_and_derives_key() {
    let bundle = mint_verified_bundle().expect("valid npkg v3 bundle should verify");
    assert!(bundle.within_target_replay_budget());
    let sigs = mint_verified_signatures(&bundle, TRANSCRIPT_DIGEST).expect("valid signatures should verify");
    let offer = valid_offer(sigs);
    let receipt = validate_hybrid_pq_handshake(&offer, &bundle).expect("valid hybrid PQ handshake should admit");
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
fn hybrid_pq_rejects_unwired_verifiers_unpkg_downgrade_witness_replay_lms_rollback_and_zero_secret() {
    let ok_nld1 = StubNld1Verifier { elapsed_us: 1_420 };
    let bundle = mint_verified_bundle().expect("valid bundle");
    assert_bundle_and_verifier_rejections(&ok_nld1, &bundle);

    let sigs = mint_verified_signatures(&bundle, TRANSCRIPT_DIGEST).expect("valid signatures");
    let mut downgrade = valid_offer(sigs.clone());
    downgrade.suite_id = "molten.transport.hybrid-pq.x25519-mlkem768.v1".to_string();
    assert_eq!(
        validate_hybrid_pq_handshake(&downgrade, &bundle),
        Err(HybridPqIssue::ClassicalOrDowngradeSuiteRejected)
    );

    let mut rollback = valid_offer(sigs.clone());
    rollback.lms_hss_leaf_index = 4;
    rollback.lms_hss_previous_leaf_index = Some(4);
    assert_eq!(validate_hybrid_pq_handshake(&rollback, &bundle), Err(HybridPqIssue::LmsHssLeafRollbackDetected));

    let other_sigs = mint_verified_signatures(&bundle, OTHER_TRANSCRIPT_DIGEST).expect("other transcript sigs");
    assert_eq!(
        validate_hybrid_pq_handshake(&valid_offer(other_sigs), &bundle),
        Err(HybridPqIssue::TranscriptMismatch)
    );

    let mut other_bundle_desc = valid_bundle_descriptor();
    other_bundle_desc.proof_digest_ref = OTHER_PROOF_DIGEST.to_string();
    let other_bundle =
        validate_npkg_v3_crypto_bundle(&other_bundle_desc, LEAN_DIGEST, &ok_nld1).expect("other bundle verifies");
    let mut cross_bundle_offer = valid_offer(sigs);
    cross_bundle_offer.bundle_proof_ref = OTHER_PROOF_DIGEST.to_string();
    assert_eq!(
        validate_hybrid_pq_handshake(&cross_bundle_offer, &other_bundle),
        Err(HybridPqIssue::BundleProofMismatch)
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
