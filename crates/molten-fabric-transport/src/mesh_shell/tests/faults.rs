// r[verify molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;

#[tokio::test]
async fn lost_ack_wrong_stream_ack_and_corrupt_digest_classify_strictly_uncertain() {
    let cases = [
        (0x21u8, 0x22u8, FaultMode::WithholdAck, AckAnomaly::AbsentAck),
        (0x23u8, 0x24u8, FaultMode::WrongStreamIdAck, AckAnomaly::WrongStreamId),
        (0x25u8, 0x26u8, FaultMode::CorruptDigestAck, AckAnomaly::DigestMismatch),
    ];
    for (srv_seed, cli_seed, fault_mode, expected_anomaly) in cases {
        let (server, client) = bind_admitted_pair(AdmittedPairSpec {
            srv_seed,
            cli_seed,
            max_conns: 4,
            io_timeout_ms: 300,
        })
        .await;
        let target = server.explicit_target();
        let ingress = server.spawn_bounded_ingress(fault_mode);

        let receipt = client
            .send_request(&target, MeshFrameSequence::new(1), b"planted-negative", MeshTickMs::new(500))
            .await
            .expect("returns typed Uncertain verdict without silent retry");
        assert_eq!(receipt.verdict.outcome, DeliveryOutcome::Uncertain);
        assert_eq!(receipt.verdict.retry, RetryDisposition::UnsafeWithoutReconciliation);
        assert_eq!(receipt.verdict.boundary, None);
        assert_eq!(receipt.verdict.anomaly, Some(expected_anomaly));

        ingress.shutdown().await;
        client.close().await;
        server.close().await;
    }
}

#[tokio::test]
async fn mixed_profile_alpn_and_unadmitted_peer_are_rejected_fail_closed() {
    let server = IrohPeerMesh::bind(loopback_zero(), make_capability(0x41, "mix-srv"), direct_lan_config(4, 500), None)
        .await
        .expect("bind server");
    let ingress = server.spawn_bounded_ingress(FaultMode::Normal);
    let server_addr =
        iroh::EndpointAddr::from_parts(server.local_endpoint_id(), [iroh::TransportAddr::Ip(server.local_addr())]);

    let legacy_ep = bind_raw_client(0x42).await;
    server
        .admit_peer(PeerAdmission {
            endpoint_id: legacy_ep.id(),
            authority: make_authority("legacy-peer"),
        })
        .expect("admit peer identity");
    let mixed_attempt = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        legacy_ep.connect(server_addr.clone(), LEGACY_ECHO_ALPN.as_bytes()),
    )
    .await;
    assert!(!matches!(mixed_attempt, Ok(Ok(_))), "legacy echo ALPN must be refused fail-closed");

    let rogue_ep = bind_raw_client(0x43).await;
    let rogue_dial = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        rogue_ep.connect(server_addr, MESH_POOL_V2_ALPN.as_bytes()),
    )
    .await;
    if let Ok(Ok(conn)) = rogue_dial {
        let closed = tokio::time::timeout(std::time::Duration::from_secs(2), conn.closed()).await;
        assert!(closed.is_ok(), "after_handshake hook must close unadmitted peer connection");
    }

    legacy_ep.close().await;
    rogue_ep.close().await;
    ingress.shutdown().await;
    server.close().await;
}

async fn bind_raw_client(seed: u8) -> iroh::Endpoint {
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .dns_resolver(build_hardened_dns_resolver())
        .clear_ip_transports()
        .bind_addr(loopback_zero())
        .expect("bind addr")
        .secret_key(make_secret_key(seed))
        .bind()
        .await
        .expect("bind raw client")
}
