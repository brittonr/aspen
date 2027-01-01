use super::testsupport::*;
use super::*;

// r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
#[test]
fn npkg_v3_admission_rejects_unpkg_and_corrupted_nld1_and_admits_valid_fat_bundle() {
    let verifier = TestLeanVerifier(TestReplayBehavior::Verified { elapsed_us: 1_450 });
    let unpkg = sample_envelope(molten_core::fabric_transport::BundleArtifactKind::UnpkgUnproved);
    assert_eq!(
        admit_npkg_v3_key_bundle(&unpkg, &verifier, LEAN_DIGEST),
        Err(molten_core::fabric_transport::HybridPqIssue::UnprovedUnpkgRejected)
    );

    let mut bad_magic = sample_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3);
    bad_magic.nld1_proof_bytes = b"BAD0-corrupted".to_vec();
    assert_eq!(
        admit_npkg_v3_key_bundle(&bad_magic, &verifier, LEAN_DIGEST),
        Err(molten_core::fabric_transport::HybridPqIssue::InvalidProofMagic)
    );

    let reject_verifier = TestLeanVerifier(TestReplayBehavior::Reject);
    let valid = sample_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3);
    assert_eq!(
        admit_npkg_v3_key_bundle(&valid, &reject_verifier, LEAN_DIGEST),
        Err(molten_core::fabric_transport::HybridPqIssue::Nld1ReplayFailed)
    );

    let admitted =
        admit_npkg_v3_key_bundle(&valid, &verifier, LEAN_DIGEST).expect("valid fat npkg v3 bundle should admit");
    assert_eq!(admitted.replay_elapsed_us(), 1_450);
}

// r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
#[test]
fn hybrid_pq_negotiator_derives_matching_directional_keys_and_blocks_downgrade_and_lms_rollback() {
    let verifier = TestLeanVerifier(TestReplayBehavior::Verified { elapsed_us: 1_200 });
    let admitted = admit_npkg_v3_key_bundle(
        &sample_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3),
        &verifier,
        LEAN_DIGEST,
    )
    .expect("bundle admits");
    let port = stub_port(TestSignatureBehavior::AcceptBoth);

    let mut initiator = HybridPqSessionNegotiator::new(admitted.clone());
    let mut responder = HybridPqSessionNegotiator::new(admitted.clone());
    let exchange_1 = sample_exchange(&admitted, 10).expect("sample exchange 1");

    let init_session = initiator
        .establish_session(&port, &exchange_1, super::PeerRole::Initiator)
        .expect("initiator session should establish");
    let resp_session = responder
        .establish_session(&port, &exchange_1, super::PeerRole::Responder)
        .expect("responder session should establish");

    assert_eq!(init_session.tx_key, resp_session.rx_key);
    assert_eq!(init_session.rx_key, resp_session.tx_key);
    assert_eq!(format!("{:?}", init_session.tx_key), "RedactedSessionKey32([REDACTED])");

    // Replaying same LMS/HSS leaf index MUST fail closed (rollback protection).
    assert_eq!(
        initiator.establish_session(&port, &exchange_1, super::PeerRole::Initiator),
        Err(molten_core::fabric_transport::HybridPqIssue::LmsHssLeafRollbackDetected)
    );

    // Downgrade offer MUST fail closed.
    let mut downgrade = sample_exchange(&admitted, 11).expect("downgrade exchange");
    downgrade.offered_suite_id = "molten.transport.classical.x25519-only.v1".to_owned();
    assert_eq!(
        initiator.establish_session(&port, &downgrade, super::PeerRole::Initiator),
        Err(molten_core::fabric_transport::HybridPqIssue::ClassicalOrDowngradeSuiteRejected)
    );

    verify_signature_failure_cases(&mut initiator, &admitted);
}

fn verify_signature_failure_cases(initiator: &mut HybridPqSessionNegotiator, admitted: &AdmittedNpkgV3KeyBundle) {
    let exchange_2 = sample_exchange(admitted, 12).expect("sample exchange 2");
    assert_eq!(
        initiator.establish_session(
            &stub_port(TestSignatureBehavior::RejectMlDsa87),
            &exchange_2,
            super::PeerRole::Initiator
        ),
        Err(molten_core::fabric_transport::HybridPqIssue::MlDsa87VerificationFailed)
    );
    assert_eq!(
        initiator.establish_session(
            &stub_port(TestSignatureBehavior::RejectLmsHss),
            &exchange_2,
            super::PeerRole::Initiator
        ),
        Err(molten_core::fabric_transport::HybridPqIssue::LmsHssVerificationFailed)
    );
    assert_eq!(
        initiator.establish_session(
            &stub_port(TestSignatureBehavior::MismatchMlDsa87Bytes),
            &exchange_2,
            super::PeerRole::Initiator
        ),
        Err(molten_core::fabric_transport::HybridPqIssue::MlDsa87VerificationFailed)
    );
}

// r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
#[test]
fn persistent_lms_store_blocks_leaf_rollback_across_negotiator_restart() {
    let verifier = TestLeanVerifier(TestReplayBehavior::Verified { elapsed_us: 1_100 });
    let admitted = admit_npkg_v3_key_bundle(
        &sample_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3),
        &verifier,
        LEAN_DIGEST,
    )
    .expect("bundle admits");
    let port = stub_port(TestSignatureBehavior::AcceptBoth);
    let mut store = TestPersistentLmsStore::default();
    let exchange_10 = sample_exchange(&admitted, 10).expect("sample exchange 10");

    let mut before_restart = HybridPqSessionNegotiator::new(admitted.clone());
    before_restart
        .establish_session_with_lms_store(&port, &mut store, &exchange_10, super::PeerRole::Initiator)
        .expect("first session with persistent LMS store admits");

    // Fresh negotiator simulating process restart MUST still reject replayed leaf 10.
    let mut after_restart = HybridPqSessionNegotiator::new(admitted);
    assert_eq!(
        after_restart.establish_session_with_lms_store(&port, &mut store, &exchange_10, super::PeerRole::Initiator),
        Err(molten_core::fabric_transport::HybridPqIssue::LmsHssLeafRollbackDetected)
    );
}
