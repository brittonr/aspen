//! Live integration tests for:
//! 1. `<100 ms` priority revocation lane on `molten/observe/1` wired into live `IrohPeerMesh`
//!    (`molten/mesh-pool/2`) stream owners AND `ContinuityReplica` (mid-stream halt, Continuity
//!    assertion retraction, post-revocation reconnect refusal before original expiry).
//! 2. Hybrid PQ `.npkg v3` session gate (`X25519 + ML-KEM-1024 + ML-DSA-87 + LMS/HSS`) planted
//!    negatives.
#![feature(register_tool)]
#![register_tool(octet)]
// r[verify molten.authority.midstream_observe_revocation]
// r[verify molten.authority.ephemeral_hardware_attested_leases]
// r[verify molten.fabric_transport.hybrid_pq_mesh_key_exchange]

mod handshake;
mod support;

struct RevocationHarness {
    server: molten_fabric_transport::mesh_shell::IrohPeerMesh,
    client: molten_fabric_transport::mesh_shell::IrohPeerMesh,
    publisher: molten_fabric_transport::revocation_lane::ObservePriorityRevocationPublisher,
    fence: molten_node_host::observability::ObserveGrantFence,
    enforcer: molten_fabric_transport::revocation_lane::MeshPriorityRevocationEnforcer,
}

async fn setup_revocation_harness(cap_id: &str) -> Result<RevocationHarness, String> {
    let server = molten_fabric_transport::mesh_shell::IrohPeerMesh::bind(
        support::loopback_zero(),
        support::make_capability(0x21, "srv")?,
        support::direct_lan_config()?,
        None,
    )
    .await
    .map_err(|e| format!("bind server mesh: {e}"))?;
    let client = molten_fabric_transport::mesh_shell::IrohPeerMesh::bind(
        support::loopback_zero(),
        support::make_capability(0x22, "cli")?,
        support::direct_lan_config()?,
        None,
    )
    .await
    .map_err(|e| format!("bind client mesh: {e}"))?;
    let publisher = molten_fabric_transport::revocation_lane::ObservePriorityRevocationPublisher::new();
    let fence = molten_node_host::observability::ObserveGrantFence::new(1);
    let enforcer =
        molten_fabric_transport::revocation_lane::MeshPriorityRevocationEnforcer::attach(fence.clone(), &publisher);
    enforcer
        .admit_capability_and_peer(cap_id, &server, molten_fabric_transport::mesh_shell::PeerAdmission {
            endpoint_id: client.local_endpoint_id(),
            authority: support::make_authority("cli"),
        })
        .map_err(|e| format!("initial peer admission: {e}"))?;
    client
        .admit_peer(molten_fabric_transport::mesh_shell::PeerAdmission {
            endpoint_id: server.local_endpoint_id(),
            authority: support::make_authority("srv"),
        })
        .map_err(|e| format!("client admits server: {e}"))?;
    debug_assert_ne!(server.local_endpoint_id(), client.local_endpoint_id());
    debug_assert!(!cap_id.is_empty());
    Ok(RevocationHarness {
        server,
        client,
        publisher,
        fence,
        enforcer,
    })
}

async fn assert_post_revocation_send_halted(
    client: &molten_fabric_transport::mesh_shell::IrohPeerMesh,
    target: &molten_fabric_transport::mesh_shell::PeerTargetAddr,
) {
    let post_revoke_send = client
        .send_request(
            target,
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
}

fn assert_reconnect_and_reassert_denied(
    enforcer: &mut molten_fabric_transport::revocation_lane::MeshPriorityRevocationEnforcer,
    server: &molten_fabric_transport::mesh_shell::IrohPeerMesh,
    client_id: iroh::EndpointId,
    replica_and_env: (
        &mut molten_node_host::continuity_dataspace::ContinuityReplica,
        molten_node_host::continuity_dataspace::ContinuityAssertionEnvelope,
    ),
) -> Result<(), String> {
    let (replica, assertion_env) = replica_and_env;
    let cap_id = assertion_env.capability_id.clone();
    let reconnect_err =
        match enforcer.admit_capability_and_peer(&cap_id, server, molten_fabric_transport::mesh_shell::PeerAdmission {
            endpoint_id: client_id,
            authority: support::make_authority("cli"),
        }) {
            Ok(()) => return Err(String::from("revoked capability reconnect must deny before original expiry")),
            Err(err) => err,
        };
    assert!(matches!(
        reconnect_err,
        molten_fabric_transport::revocation_lane::RevocationLaneError::HostLane(
            molten_node_host::observability::PriorityRevocationLaneError::CapabilityRevoked {
                ref capability_id,
                original_lease_expires_at_tick: 900,
                ..
            }
        ) if capability_id == &cap_id
    ));

    let reassert_env = molten_node_host::continuity_dataspace::ContinuityAssertionEnvelope {
        service_generation: 3,
        lease_epoch: 3,
        ..assertion_env
    };
    let reassert_err = match replica.admit_assertion("tile-desktop", &reassert_env, 200) {
        Ok(_) => return Err(String::from("re-asserting revoked capability before original expiry must deny")),
        Err(err) => err,
    };
    assert_eq!(reassert_err.reason_code, "capability-revoked");
    Ok(())
}

// r[verify molten.authority.midstream_observe_revocation]
// r[verify molten.authority.ephemeral_hardware_attested_leases]
#[tokio::test]
async fn live_priority_revocation_lane_halts_iroh_mesh_retracts_continuity_under_100ms_and_denies_reconnect() {
    let cap_id = "cap-biometric-drop-lease-1";
    let mut harness = setup_revocation_harness(cap_id).await.expect("setup revocation harness");
    let clock = support::LiveTestClock {
        origin: std::time::Instant::now(),
        now: std::time::Instant::now,
    };
    let ingress = harness.server.spawn_bounded_ingress(molten_fabric_transport::mesh_shell::FaultMode::Normal);
    let target = harness.server.explicit_target();
    let send_ok = harness
        .client
        .send_request(
            &target,
            molten_fabric_transport::MeshFrameSequence::new(1),
            b"continuity-drop-chunk-1",
            molten_fabric_transport::MeshTickMs::new(100),
        )
        .await
        .expect("pre-revocation frame succeeds");
    assert_eq!(send_ok.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);

    let (mut replica, assertion_env, admitted_ref) =
        support::setup_continuity_replica(cap_id).expect("setup continuity replica");
    let directive = molten_node_host::observability::PriorityRevocationDirective {
        revocation_id: String::from("rev-live-001"),
        capability_id: cap_id.to_owned(),
        namespace_id: support::NS_PERSONAL.to_owned(),
        origin_node: String::from("tile-desktop"),
        owner_session: String::from("sess-tile"),
        target_endpoint_id: format!("iroh:{}", harness.client.local_endpoint_id()),
        revocation_epoch: 2,
        revoked_by_node: support::AUTHORITY_NODE.to_owned(),
        reason: String::from("mid-stream-operator-revoke"),
        issued_at_tick: 150,
        original_lease_expires_at_tick: 900,
        authority_signature_ref: support::SIG_REF.to_owned(),
    };
    let event_ref = harness.publisher.publish_revocation(&directive, &clock).expect("publish revocation");
    let receipt = harness
        .enforcer
        .recv_and_enforce_next(
            &harness.server,
            molten_fabric_transport::revocation_lane::EnforcementTarget {
                target_endpoint: harness.client.local_endpoint_id(),
                authenticated_sender: support::AUTHORITY_NODE,
                replica: Some(&mut replica),
                now_tick: 150,
            },
            &clock,
        )
        .await
        .expect("priority revocation enforces within <100ms");

    assert_eq!(receipt.event_ref, event_ref);
    assert!(receipt.within_100ms_slo, "expected <100ms SLO, observed {}ms", receipt.observed_propagation_ms);
    assert!(receipt.observed_propagation_ms < 100);
    assert!(receipt.halted_stream_count >= 1);
    assert!(receipt.retracted_assertion_refs.contains(&admitted_ref));
    assert_eq!(replica.active_assertion_count(support::NS_PERSONAL), 0);
    assert!(harness.fence.is_grant_revoked(cap_id));

    assert_post_revocation_send_halted(&harness.client, &target).await;
    assert_reconnect_and_reassert_denied(
        &mut harness.enforcer,
        &harness.server,
        harness.client.local_endpoint_id(),
        (&mut replica, assertion_env),
    )
    .expect("reconnect and reassert denied");

    ingress.shutdown().await;
    harness.client.close().await;
    harness.server.close().await;
}
