//! Hybrid PQ `.npkg v3` mesh session gate conformance & planted negative integration tests.
// r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]

use molten_core::fabric_transport::HybridPqSignatureVerifierPort;
use molten_transport_fabric::hybrid_pq_mesh::MeshHybridPqCryptoPort;
use molten_transport_fabric::hybrid_pq_mesh::MeshNld1VerifierPort;

const ML_KEM_1024_CT_LEN: usize = 1_568;
const ML_DSA_87_SIG_LEN: usize = 4_627;

#[derive(Clone, Copy)]
#[octet::sealed_enum]
enum TestNld1Outcome {
    Verified { elapsed_us: u64 },
}

struct TestNld1Port(TestNld1Outcome);

impl MeshNld1VerifierPort for TestNld1Port {
    fn replay_nld1_proof(
        &self,
        _bundle_bytes: &[u8],
        nld1_proof_bytes: &[u8],
        _expected_lean_kernel_digest_ref: &str,
    ) -> Result<u64, molten_core::fabric_transport::HybridPqIssue> {
        match self.0 {
            TestNld1Outcome::Verified { elapsed_us } if nld1_proof_bytes.starts_with(b"NLD1") => Ok(elapsed_us),
            TestNld1Outcome::Verified { .. } => Err(molten_core::fabric_transport::HybridPqIssue::Nld1ReplayFailed),
        }
    }
}

#[derive(Clone, Copy)]
#[octet::sealed_enum]
enum TestPqSigBehavior {
    AcceptBoth,
    RejectMlDsa87,
    RejectLmsHss,
}

struct TestStubPqCryptoPort(TestPqSigBehavior);

impl HybridPqSignatureVerifierPort for TestStubPqCryptoPort {
    fn verify_hybrid_pq_signatures(
        &self,
        _admitted_bundle: &molten_core::fabric_transport::VerifiedNpkgV3Bundle,
        _input: &molten_core::fabric_transport::HybridPqSignatureVerifyInput<'_>,
    ) -> Result<(), molten_core::fabric_transport::HybridPqIssue> {
        match self.0 {
            TestPqSigBehavior::AcceptBoth => Ok(()),
            TestPqSigBehavior::RejectMlDsa87 => {
                Err(molten_core::fabric_transport::HybridPqIssue::MlDsa87VerificationFailed)
            }
            TestPqSigBehavior::RejectLmsHss => {
                Err(molten_core::fabric_transport::HybridPqIssue::LmsHssVerificationFailed)
            }
        }
    }
}

impl MeshHybridPqCryptoPort for TestStubPqCryptoPort {
    fn decapsulate_and_verify(
        &self,
        admitted_bundle: &molten_core::fabric_transport::VerifiedNpkgV3Bundle,
        exchange: &molten_transport_fabric::hybrid_pq_mesh::MeshHybridPqWireExchange,
        computed_transcript_ref: &str,
    ) -> Result<
        molten_transport_fabric::hybrid_pq_mesh::MeshVerifiedPqSecrets,
        molten_core::fabric_transport::HybridPqIssue,
    > {
        let verified_signatures = molten_core::fabric_transport::verify_hybrid_pq_signatures(
            admitted_bundle,
            &molten_core::fabric_transport::HybridPqSignatureVerifyInput {
                ml_dsa_87_signature: &exchange.ml_dsa_87_peer_signature,
                lms_hss_signature: &exchange.lms_hss_root_signature,
                transcript_ref: computed_transcript_ref,
                bundle_proof_ref: &admitted_bundle.descriptor().proof_digest_ref,
            },
            self,
        )?;
        Ok(molten_transport_fabric::hybrid_pq_mesh::MeshVerifiedPqSecrets {
            x25519_shared_secret: molten_transport_fabric::hybrid_pq_mesh::RedactedMeshKey32::from_bytes([0x42; 32]),
            ml_kem_1024_shared_secret: molten_transport_fabric::hybrid_pq_mesh::RedactedMeshKey32::from_bytes(
                [0x84; 32],
            ),
            verified_signatures,
        })
    }
}

fn sample_bundle_envelope(
    kind: molten_core::fabric_transport::BundleArtifactKind,
) -> molten_transport_fabric::hybrid_pq_mesh::MeshNpkgV3BundleEnvelope {
    let bundle_bytes = b"fat-x86_64-aarch64-npkg-v3-hybrid-pq-crypto-bundle".to_vec();
    let nld1_proof_bytes = b"NLD1-lean-4.35-hybrid-pq-proof-stream".to_vec();
    debug_assert!(!bundle_bytes.is_empty());
    debug_assert!(nld1_proof_bytes.starts_with(b"NLD1"));
    molten_transport_fabric::hybrid_pq_mesh::MeshNpkgV3BundleEnvelope {
        descriptor: molten_core::fabric_transport::NpkgV3BundleDescriptor {
            schema: molten_core::fabric_transport::NPKG_V3_BUNDLE_SCHEMA.to_owned(),
            artifact_kind: kind,
            bundle_digest_ref: molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&bundle_bytes),
            proof_format_magic: molten_core::fabric_transport::NPKG_V3_PROOF_MAGIC.to_owned(),
            proof_digest_ref: molten_core::fabric_transport::compute_npkg_v3_blake3_ref(&nld1_proof_bytes),
            lean_kernel_version: molten_core::fabric_transport::NO_STD_LEAN_KERNEL_VERSION.to_owned(),
            lean_kernel_digest_ref: super::support::LEAN_DIGEST.to_owned(),
            arch_slices: vec![
                molten_core::fabric_transport::TargetArchSlice::X86_64,
                molten_core::fabric_transport::TargetArchSlice::Aarch64,
            ],
            proved_algorithms: vec![
                String::from("ml-kem-1024"),
                String::from("ml-dsa-87"),
                String::from("lms-hss"),
            ],
        },
        bundle_bytes,
        nld1_proof_bytes,
    }
}

fn sample_wire_exchange(
    gate: &molten_transport_fabric::hybrid_pq_mesh::HybridPqMeshSessionGate,
    leaf_index: u64,
) -> Result<molten_transport_fabric::hybrid_pq_mesh::MeshHybridPqWireExchange, String> {
    let init_x25519 = vec![0xA1; 32];
    let resp_x25519 = vec![0xB2; 32];
    let ct = vec![0xC3; ML_KEM_1024_CT_LEN];
    let transcript = molten_core::fabric_transport::compute_hybrid_pq_transcript_ref(
        &molten_core::fabric_transport::HybridPqTranscriptInput {
            suite_id: molten_core::fabric_transport::HYBRID_PQ_SUITE_ID,
            protocol_alpn: molten_core::fabric_transport::HYBRID_PQ_REQUIRED_ALPN,
            protocol_version: 2,
            initiator_endpoint_id: "peer-alpha",
            responder_endpoint_id: "peer-beta",
            initiator_x25519_public_key: &init_x25519,
            responder_x25519_public_key: &resp_x25519,
            ml_kem_1024_ciphertext: &ct,
            bundle_proof_ref: &gate.admitted_bundle().proof_digest_ref,
        },
    )
    .map_err(|e| format!("transcript computes: {e:?}"))?;
    debug_assert_eq!(ct.len(), ML_KEM_1024_CT_LEN);
    debug_assert!(transcript.starts_with("blake3:"));

    Ok(molten_transport_fabric::hybrid_pq_mesh::MeshHybridPqWireExchange {
        offered_suite_id: molten_core::fabric_transport::HYBRID_PQ_SUITE_ID.to_owned(),
        protocol_alpn: molten_core::fabric_transport::HYBRID_PQ_REQUIRED_ALPN.to_owned(),
        protocol_version: 2,
        initiator_endpoint_id: String::from("peer-alpha"),
        responder_endpoint_id: String::from("peer-beta"),
        initiator_x25519_public_key: init_x25519,
        responder_x25519_public_key: resp_x25519,
        ml_kem_1024_ciphertext: ct,
        ml_dsa_87_peer_signature: vec![0xD4; ML_DSA_87_SIG_LEN],
        lms_hss_root_anchor_id: String::from("root-epoch-2026"),
        lms_hss_root_signature: vec![0xE5; 2_048],
        lms_hss_leaf_index: leaf_index,
        lms_hss_max_leaves: 128,
        remote_claimed_transcript_ref: transcript,
    })
}

fn verify_pq_planted_negatives(
    initiator: &mut molten_transport_fabric::hybrid_pq_mesh::HybridPqMeshSessionGate,
    good_crypto: &TestStubPqCryptoPort,
    replayed_ex1: &molten_transport_fabric::hybrid_pq_mesh::MeshHybridPqWireExchange,
) -> Result<(), String> {
    let mut downgrade = sample_wire_exchange(initiator, 2)?;
    downgrade.offered_suite_id = String::from("molten.transport.hybrid-pq.x25519-mlkem768.v1");
    let dg_err = match initiator.establish_mesh_session(
        good_crypto,
        &downgrade,
        molten_transport_fabric::hybrid_pq_mesh::PeerHandshakeRole::Initiator,
    ) {
        Ok(_) => return Err(String::from("PQ downgrade must deny")),
        Err(err) => err,
    };
    assert_eq!(dg_err.issue, molten_core::fabric_transport::HybridPqIssue::ClassicalOrDowngradeSuiteRejected);

    let bad_mldsa = TestStubPqCryptoPort(TestPqSigBehavior::RejectMlDsa87);
    let ex2 = sample_wire_exchange(initiator, 2)?;
    let mldsa_err = match initiator.establish_mesh_session(
        &bad_mldsa,
        &ex2,
        molten_transport_fabric::hybrid_pq_mesh::PeerHandshakeRole::Initiator,
    ) {
        Ok(_) => return Err(String::from("failed ML-DSA-87 verification must deny")),
        Err(err) => err,
    };
    assert_eq!(mldsa_err.issue, molten_core::fabric_transport::HybridPqIssue::MlDsa87VerificationFailed);

    let bad_lms = TestStubPqCryptoPort(TestPqSigBehavior::RejectLmsHss);
    let lms_err = match initiator.establish_mesh_session(
        &bad_lms,
        &ex2,
        molten_transport_fabric::hybrid_pq_mesh::PeerHandshakeRole::Initiator,
    ) {
        Ok(_) => return Err(String::from("failed LMS/HSS verification must deny")),
        Err(err) => err,
    };
    assert_eq!(lms_err.issue, molten_core::fabric_transport::HybridPqIssue::LmsHssVerificationFailed);

    let rollback_err = match initiator.establish_mesh_session(
        good_crypto,
        replayed_ex1,
        molten_transport_fabric::hybrid_pq_mesh::PeerHandshakeRole::Initiator,
    ) {
        Ok(_) => return Err(String::from("LMS leaf rollback must deny")),
        Err(err) => err,
    };
    assert_eq!(rollback_err.issue, molten_core::fabric_transport::HybridPqIssue::LmsHssLeafRollbackDetected);
    Ok(())
}

// r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
#[test]
fn hybrid_pq_mesh_gate_admits_npkg_v3_and_denies_unpkg_downgrade_mldsa87_and_lms_failures() {
    let good_nld1 = TestNld1Port(TestNld1Outcome::Verified { elapsed_us: 1_380 });

    let unpkg_err = molten_transport_fabric::hybrid_pq_mesh::HybridPqMeshSessionGate::admit_bundle(
        &sample_bundle_envelope(molten_core::fabric_transport::BundleArtifactKind::UnpkgUnproved),
        &good_nld1,
        super::support::LEAN_DIGEST,
    )
    .expect_err(".unpkg bundle must deny");
    assert_eq!(unpkg_err.issue, molten_core::fabric_transport::HybridPqIssue::UnprovedUnpkgRejected);

    let slow_nld1 = TestNld1Port(TestNld1Outcome::Verified { elapsed_us: 5_001 });
    let slow_err = molten_transport_fabric::hybrid_pq_mesh::HybridPqMeshSessionGate::admit_bundle(
        &sample_bundle_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3),
        &slow_nld1,
        super::support::LEAN_DIGEST,
    )
    .expect_err("over-budget NLD1 replay must deny");
    assert_eq!(slow_err.issue, molten_core::fabric_transport::HybridPqIssue::Nld1ReplayBudgetExceeded);

    let mut initiator = molten_transport_fabric::hybrid_pq_mesh::HybridPqMeshSessionGate::admit_bundle(
        &sample_bundle_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3),
        &good_nld1,
        super::support::LEAN_DIGEST,
    )
    .expect("valid npkg v3 admits");
    let mut responder = molten_transport_fabric::hybrid_pq_mesh::HybridPqMeshSessionGate::admit_bundle(
        &sample_bundle_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3),
        &good_nld1,
        super::support::LEAN_DIGEST,
    )
    .expect("valid npkg v3 admits on responder");

    let good_crypto = TestStubPqCryptoPort(TestPqSigBehavior::AcceptBoth);
    let ex1 = sample_wire_exchange(&initiator, 1).expect("wire exchange 1");
    let init_sess = initiator
        .establish_mesh_session(
            &good_crypto,
            &ex1,
            molten_transport_fabric::hybrid_pq_mesh::PeerHandshakeRole::Initiator,
        )
        .expect("initiator hybrid PQ session succeeds");
    let resp_sess = responder
        .establish_mesh_session(
            &good_crypto,
            &ex1,
            molten_transport_fabric::hybrid_pq_mesh::PeerHandshakeRole::Responder,
        )
        .expect("responder hybrid PQ session succeeds");
    assert!(init_sess.replay_within_target_1500us);
    assert_eq!(init_sess.tx_key, resp_sess.rx_key);
    assert_eq!(init_sess.rx_key, resp_sess.tx_key);
    assert_eq!(format!("{:?}", init_sess.tx_key), "RedactedMeshKey32([REDACTED])");

    verify_pq_planted_negatives(&mut initiator, &good_crypto, &ex1).expect("planted PQ negatives denied");
}
