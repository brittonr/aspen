//! Live integration tests for:
//! 1. `<100 ms` priority revocation lane on `molten/observe/1` wired into live `IrohPeerMesh`
//!    (`molten/mesh-pool/2`) stream owners AND `ContinuityDataspaceReplica` (mid-stream halt,
//!    Continuity assertion retraction, post-revocation reconnect refusal before original expiry).
//! 2. Hybrid PQ `.npkg v3` session gate (`X25519 + ML-KEM-1024 + ML-DSA-87 + LMS/HSS`) planted
//!    negatives (`.unpkg` rejection, `NLD1` replay budget, PQ downgrade refusal, `ML-DSA-87` and
//!    `LMS/HSS` verification failure, and `LMS/HSS` leaf rollback).
// r[verify molten.authority.midstream_observe_revocation]
// r[verify molten.authority.ephemeral_hardware_attested_leases]
// r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]

use molten_core::fabric_transport::HybridPqSignatureVerifierPort;
use molten_fabric_transport::revocation_lane::RevocationClockPort;
use molten_transport_fabric::hybrid_pq_mesh::MeshHybridPqCryptoPort;
use molten_transport_fabric::hybrid_pq_mesh::MeshNld1VerifierPort;

const AUTHORITY_NODE: &str = "aspen-authority";
const NS_PERSONAL: &str = "continuity.personal.britton";
const SIG_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const LEAN_DIGEST: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const ML_KEM_1024_CT_LEN: usize = 1_568;
const ML_DSA_87_SIG_LEN: usize = 4_627;

struct LiveTestClock {
    origin: std::time::Instant,
}

impl RevocationClockPort for LiveTestClock {
    fn now_ms(&self) -> u64 {
        let elapsed = self.origin.elapsed();
        elapsed.as_secs().saturating_mul(1_000).saturating_add(u64::from(elapsed.subsec_millis()))
    }
}

fn loopback_zero() -> std::net::SocketAddr {
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0)
}

fn blake3_tag(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

fn make_capability(seed: u8, tag: &str) -> Result<molten_fabric_transport::EndpointCapability, String> {
    molten_fabric_transport::EndpointCapability::from_secret_bytes(
        [seed; molten_fabric_transport::IROH_SECRET_KEY_BYTES],
        blake3_tag(tag),
    )
    .map_err(|e| format!("endpoint capability: {e}"))
}

fn make_authority(tag: &str) -> molten_fabric_transport::PeerIdentityRefs {
    molten_fabric_transport::PeerIdentityRefs {
        transport_identity_ref: blake3_tag(&format!("transport-{tag}")),
        membership_ref: Some(blake3_tag(&format!("member-{tag}"))),
        application_principal_ref: Some(blake3_tag(&format!("principal-{tag}"))),
        trust_decision_ref: Some(blake3_tag(&format!("trust-{tag}"))),
        capability_authority_ref: Some(blake3_tag(&format!("ucan-{tag}"))),
        bootstrap_policy_ref: None,
    }
}

fn direct_lan_config() -> Result<molten_fabric_transport::mesh_shell::PeerPoolConfig, String> {
    Ok(molten_fabric_transport::mesh_shell::PeerPoolConfig {
        bounds: molten_fabric_transport::MeshPoolBounds {
            capacity: molten_fabric_transport::PeerPoolCapacity::new(8).map_err(|e| format!("cap: {e:?}"))?,
            stream_budget: molten_fabric_transport::StreamBudget {
                max_bidi_streams: molten_fabric_transport::BidiStreamLimit::new(32)
                    .map_err(|e| format!("bidi: {e:?}"))?,
                max_uni_streams: molten_fabric_transport::UniStreamLimit::new(8).map_err(|e| format!("uni: {e:?}"))?,
                max_inflight_frames: molten_fabric_transport::InflightFrameLimit::new(64)
                    .map_err(|e| format!("inflight: {e:?}"))?,
            },
            max_frame_bytes: molten_fabric_transport::MeshFrameBytes::new(65_536)
                .map_err(|e| format!("max frame: {e:?}"))?,
            idle_timeout_ms: molten_fabric_transport::MeshDurationMs::new(15_000)
                .map_err(|e| format!("idle: {e:?}"))?,
            total_timeout_ms: molten_fabric_transport::MeshDurationMs::new(30_000)
                .map_err(|e| format!("total: {e:?}"))?,
        },
        initial_generation: molten_fabric_transport::MeshGeneration::new(1).map_err(|e| format!("gen 1: {e:?}"))?,
        profile_mode: molten_fabric_transport::mesh_shell::ProfileMode::DirectLanStrict,
        max_ingress_connections: molten_fabric_transport::PeerPoolCapacity::new(8)
            .map_err(|e| format!("ingress cap: {e:?}"))?,
        max_ingress_inflight_ops: molten_fabric_transport::InflightFrameLimit::new(32)
            .map_err(|e| format!("inflight ops: {e:?}"))?,
        max_per_peer_inflight_ops: 8,
        connect_timeout: std::time::Duration::from_secs(4),
        io_timeout: std::time::Duration::from_millis(800),
    })
}

fn packed_continuity_assertion(label: &'static str, payload: &str) -> Result<Vec<u8>, String> {
    let val = molten_preserves_shell::record(label, vec![molten_preserves_shell::string(payload)]);
    molten_preserves_shell::canonical_bytes(&val).map_err(|e| format!("canonical preserves bytes: {e}"))
}

// r[verify molten.authority.midstream_observe_revocation]
// r[verify molten.authority.ephemeral_hardware_attested_leases]
#[tokio::test]
async fn live_priority_revocation_lane_halts_iroh_mesh_retracts_continuity_under_100ms_and_denies_reconnect() {
    let server = molten_fabric_transport::mesh_shell::IrohPeerMesh::bind(
        loopback_zero(),
        make_capability(0x21, "srv").expect("srv cap"),
        direct_lan_config().expect("srv cfg"),
        None,
    )
    .await
    .expect("bind server mesh");
    let client = molten_fabric_transport::mesh_shell::IrohPeerMesh::bind(
        loopback_zero(),
        make_capability(0x22, "cli").expect("cli cap"),
        direct_lan_config().expect("cli cfg"),
        None,
    )
    .await
    .expect("bind client mesh");
    let clock = LiveTestClock {
        origin: std::time::Instant::now(),
    };

    let publisher = molten_fabric_transport::revocation_lane::ObservePriorityRevocationPublisher::new();
    let fence = molten_node_host::observability::ObserveGrantFence::new(1);
    let mut enforcer =
        molten_fabric_transport::revocation_lane::MeshPriorityRevocationEnforcer::attach(fence.clone(), &publisher);

    let cap_id = "cap-biometric-drop-lease-1";
    enforcer
        .admit_capability_and_peer(cap_id, &server, molten_fabric_transport::mesh_shell::PeerAdmission {
            endpoint_id: client.local_endpoint_id(),
            authority: make_authority("cli"),
        })
        .expect("initial peer admission succeeds");
    client
        .admit_peer(molten_fabric_transport::mesh_shell::PeerAdmission {
            endpoint_id: server.local_endpoint_id(),
            authority: make_authority("srv"),
        })
        .expect("client admits server");

    // Start bounded ingress echo handler on server mesh.
    let ingress = server.spawn_bounded_ingress(molten_fabric_transport::mesh_shell::FaultMode::Normal);

    // 1. Positive control: active stream on molten/mesh-pool/2 exchanges a frame cleanly BEFORE
    //    revocation.
    let target = server.explicit_target();
    let send_ok = client
        .send_request(
            &target,
            molten_fabric_transport::MeshFrameSequence::new(1),
            b"continuity-drop-chunk-1",
            molten_fabric_transport::MeshTickMs::new(100),
        )
        .await
        .expect("pre-revocation frame succeeds");
    assert_eq!(send_ok.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);

    // 2. Setup ContinuityDataspaceReplica with an active WorkspaceContinuityAssertion bound to `cap_id`
    //    with original lease expiry tick = 900 (ttl = 800 <= 900 max_ticks).
    let mut replica = molten_node_host::continuity_dataspace::ContinuityDataspaceReplica::new();
    replica
        .admit_namespace(
            molten_node_host::continuity_dataspace::ContinuityNamespaceDescriptor::standard(
                NS_PERSONAL,
                "onix-mesh-ext",
                1,
                "cap.continuity.personal",
                900,
            )
            .with_authority_node(AUTHORITY_NODE),
        )
        .expect("admit personal namespace");
    replica
        .admit_peer_grant(
            molten_node_host::continuity_dataspace::ContinuityPeerGrant::standard(
                "tile-desktop",
                "sess-tile",
                NS_PERSONAL,
                cap_id,
                900,
            ),
            10,
        )
        .expect("admit peer grant");
    let assertion_env = molten_node_host::continuity_dataspace::ContinuityAssertionEnvelope {
        namespace_id: NS_PERSONAL.to_owned(),
        schema_ref: molten_core::fabric::CONTINUITY_ASSERTION_SCHEMA_REF.to_owned(),
        origin_node: String::from("tile-desktop"),
        owner_session: String::from("sess-tile"),
        service_generation: 1,
        lease_epoch: 1,
        lease_expires_tick: 900,
        capability_id: cap_id.to_owned(),
        packed_bytes: packed_continuity_assertion("WorkspaceContinuityAssertion", "opaque-workspace-state-v1")
            .expect("canonical preserves bytes"),
    };
    let admitted_assertion =
        replica.admit_assertion("tile-desktop", &assertion_env, 100).expect("admit continuity assertion");
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 1);

    // 3. Publish priority revocation on `molten/observe/1` at tick 150 (LONG BEFORE original expiry
    //    900).
    let directive = molten_node_host::observability::PriorityRevocationDirective {
        revocation_id: String::from("rev-live-001"),
        capability_id: cap_id.to_owned(),
        namespace_id: NS_PERSONAL.to_owned(),
        origin_node: String::from("tile-desktop"),
        owner_session: String::from("sess-tile"),
        target_endpoint_id: format!("iroh:{}", client.local_endpoint_id()),
        revocation_epoch: 2,
        revoked_by_node: AUTHORITY_NODE.to_owned(),
        reason: String::from("mid-stream-operator-revoke"),
        issued_at_tick: 150,
        original_lease_expires_at_tick: 900,
        authority_signature_ref: SIG_REF.to_owned(),
    };
    let event_ref = publisher.publish_revocation(&directive, &clock).expect("publish revocation");
    let receipt = enforcer
        .recv_and_enforce_next(
            &server,
            molten_fabric_transport::revocation_lane::EnforcementTarget {
                target_endpoint: client.local_endpoint_id(),
                authenticated_sender: AUTHORITY_NODE,
                replica: Some(&mut replica),
                now_tick: 150,
            },
            &clock,
        )
        .await
        .expect("priority revocation enforces within <100ms");

    // Verify <100 ms propagation telemetry, halted stream count, and retracted Continuity assertions!
    assert_eq!(receipt.event_ref, event_ref);
    assert!(receipt.within_100ms_slo, "expected <100ms SLO, observed {}ms", receipt.observed_propagation_ms);
    assert!(receipt.observed_propagation_ms < 100);
    assert!(receipt.halted_stream_count >= 1);
    assert!(receipt.retracted_assertion_refs.contains(&admitted_assertion.assertion_ref));
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 0);
    assert!(fence.is_grant_revoked(cap_id));

    // 4. Mid-stream halt: next frame on the client's previously open pooled connection MUST fail
    //    (cannot return DeliveryOutcome::Delivered after server fenced & revoked peer).
    let post_revoke_send = client
        .send_request(
            &target,
            molten_fabric_transport::MeshFrameSequence::new(2),
            b"continuity-drop-chunk-2-must-halt",
            molten_fabric_transport::MeshTickMs::new(160),
        )
        .await;
    match post_revoke_send {
        Ok(rec) => assert_eq!(
            rec.verdict.outcome,
            molten_fabric_transport::DeliveryOutcome::Uncertain,
            "halted mid-stream send must classify Uncertain, never Delivered"
        ),
        Err(err) => assert!(
            matches!(
                err,
                molten_fabric_transport::mesh_shell::FrameError::TransportIo(_)
                    | molten_fabric_transport::mesh_shell::FrameError::Timeout(_)
                    | molten_fabric_transport::mesh_shell::FrameError::PeerNotAdmitted
                    | molten_fabric_transport::mesh_shell::FrameError::Relay(
                        molten_fabric_transport::MeshRelayIssue::MemberRevoked
                    )
            ),
            "unexpected post-revocation transport error: {err:?}"
        ),
    }

    // 5. Post-revocation reconnect BEFORE original lease expiry (tick 200 << 900) MUST deny fail-closed
    //    with exact typed errors on BOTH transport enforcer AND Continuity replica!
    let reconnect_err = enforcer
        .admit_capability_and_peer(cap_id, &server, molten_fabric_transport::mesh_shell::PeerAdmission {
            endpoint_id: client.local_endpoint_id(),
            authority: make_authority("cli"),
        })
        .expect_err("revoked capability reconnect must deny before original expiry");
    assert!(matches!(
        reconnect_err,
        molten_fabric_transport::revocation_lane::RevocationLaneError::HostLane(molten_node_host::observability::PriorityRevocationLaneError::CapabilityRevoked {
            ref capability_id,
            original_lease_expires_at_tick: 900,
            ..
        }) if capability_id == cap_id
    ));

    let reassert_env = molten_node_host::continuity_dataspace::ContinuityAssertionEnvelope {
        service_generation: 3,
        lease_epoch: 3,
        ..assertion_env
    };
    let reassert_err = replica
        .admit_assertion("tile-desktop", &reassert_env, 200)
        .expect_err("re-asserting revoked capability before original expiry must deny");
    assert_eq!(reassert_err.reason_code, "capability-revoked");

    ingress.shutdown().await;
    client.close().await;
    server.close().await;
}

// ---------------------------------------------------------------------------
// Hybrid PQ `.npkg v3` mesh session gate conformance & planted negatives
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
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
    molten_transport_fabric::hybrid_pq_mesh::MeshNpkgV3BundleEnvelope {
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

// r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]
#[test]
fn hybrid_pq_mesh_gate_admits_npkg_v3_and_denies_unpkg_downgrade_mldsa87_and_lms_failures() {
    let good_nld1 = TestNld1Port(TestNld1Outcome::Verified { elapsed_us: 1_380 });

    // 1. Planted negative: `.unpkg` unproved bundle denies with UnprovedUnpkgRejected.
    let unpkg_err = molten_transport_fabric::hybrid_pq_mesh::HybridPqMeshSessionGate::admit_bundle(
        &sample_bundle_envelope(molten_core::fabric_transport::BundleArtifactKind::UnpkgUnproved),
        &good_nld1,
        LEAN_DIGEST,
    )
    .expect_err(".unpkg bundle must deny");
    assert_eq!(unpkg_err.issue, molten_core::fabric_transport::HybridPqIssue::UnprovedUnpkgRejected);

    // 2. Planted negative: NLD1 replay budget exceeded (> 5_000 us) denies with
    //    Nld1ReplayBudgetExceeded.
    let slow_nld1 = TestNld1Port(TestNld1Outcome::Verified { elapsed_us: 5_001 });
    let slow_err = molten_transport_fabric::hybrid_pq_mesh::HybridPqMeshSessionGate::admit_bundle(
        &sample_bundle_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3),
        &slow_nld1,
        LEAN_DIGEST,
    )
    .expect_err("over-budget NLD1 replay must deny");
    assert_eq!(slow_err.issue, molten_core::fabric_transport::HybridPqIssue::Nld1ReplayBudgetExceeded);

    // 3. Positive: Valid fat x86_64+aarch64 `.npkg v3` admits within ~1.5 ms budget & derives matching
    //    keys.
    let mut initiator = molten_transport_fabric::hybrid_pq_mesh::HybridPqMeshSessionGate::admit_bundle(
        &sample_bundle_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3),
        &good_nld1,
        LEAN_DIGEST,
    )
    .expect("valid npkg v3 admits");
    let mut responder = molten_transport_fabric::hybrid_pq_mesh::HybridPqMeshSessionGate::admit_bundle(
        &sample_bundle_envelope(molten_core::fabric_transport::BundleArtifactKind::NpkgV3),
        &good_nld1,
        LEAN_DIGEST,
    )
    .expect("valid npkg v3 admits on responder");

    let good_crypto = TestStubPqCryptoPort(TestPqSigBehavior::AcceptBoth);
    let ex1 = sample_wire_exchange(&initiator, 1).expect("wire exchange 1");
    let init_sess = initiator
        .establish_mesh_session(&good_crypto, &ex1, true)
        .expect("initiator hybrid PQ session succeeds");
    let resp_sess = responder
        .establish_mesh_session(&good_crypto, &ex1, false)
        .expect("responder hybrid PQ session succeeds");
    assert!(init_sess.replay_within_target_1500us);
    assert_eq!(init_sess.tx_key, resp_sess.rx_key);
    assert_eq!(init_sess.rx_key, resp_sess.tx_key);
    assert_eq!(format!("{:?}", init_sess.tx_key), "RedactedMeshKey32([REDACTED])");

    // 4. Planted negative: Classical / ML-KEM-768 PQ downgrade denies with
    //    ClassicalOrDowngradeSuiteRejected.
    let mut downgrade = sample_wire_exchange(&initiator, 2).expect("downgrade exchange");
    downgrade.offered_suite_id = String::from("molten.transport.hybrid-pq.x25519-mlkem768.v1");
    let dg_err = initiator
        .establish_mesh_session(&good_crypto, &downgrade, true)
        .expect_err("PQ downgrade must deny");
    assert_eq!(dg_err.issue, molten_core::fabric_transport::HybridPqIssue::ClassicalOrDowngradeSuiteRejected);

    // 5. Planted negative: ML-DSA-87 signature verification failure denies with
    //    MlDsa87VerificationFailed.
    let bad_mldsa = TestStubPqCryptoPort(TestPqSigBehavior::RejectMlDsa87);
    let ex2 = sample_wire_exchange(&initiator, 2).expect("wire exchange 2");
    let mldsa_err = initiator
        .establish_mesh_session(&bad_mldsa, &ex2, true)
        .expect_err("failed ML-DSA-87 verification must deny");
    assert_eq!(mldsa_err.issue, molten_core::fabric_transport::HybridPqIssue::MlDsa87VerificationFailed);

    // 6. Planted negative: LMS/HSS signature verification failure denies with LmsHssVerificationFailed.
    let bad_lms = TestStubPqCryptoPort(TestPqSigBehavior::RejectLmsHss);
    let lms_err = initiator
        .establish_mesh_session(&bad_lms, &ex2, true)
        .expect_err("failed LMS/HSS verification must deny");
    assert_eq!(lms_err.issue, molten_core::fabric_transport::HybridPqIssue::LmsHssVerificationFailed);

    // 7. Planted negative: LMS/HSS leaf rollback (replaying leaf 1) denies with
    //    LmsHssLeafRollbackDetected.
    let rollback_err =
        initiator.establish_mesh_session(&good_crypto, &ex1, true).expect_err("LMS leaf rollback must deny");
    assert_eq!(rollback_err.issue, molten_core::fabric_transport::HybridPqIssue::LmsHssLeafRollbackDetected);
}
