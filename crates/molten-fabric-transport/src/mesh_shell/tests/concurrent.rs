// r[verify molten.fabric_transport.bounded_concurrent_ingress]

use super::*;

#[tokio::test]
async fn refuses_connections_beyond_semaphore_ceiling() {
    let (server, peer_a) = bind_admitted_pair(AdmittedPairSpec {
        srv_seed: 0x61,
        cli_seed: 0x62,
        max_conns: 1,
        io_timeout_ms: 2_000,
    })
    .await;
    let peer_b = IrohPeerMesh::bind(loopback_zero(), make_capability(0x63, "sat-b"), direct_lan_config(4, 500), None)
        .await
        .expect("bind peer b");
    server
        .admit_peer(PeerAdmission {
            endpoint_id: peer_b.local_endpoint_id(),
            authority: make_authority("sat-b"),
        })
        .expect("admit peer b");
    peer_b
        .admit_peer(PeerAdmission {
            endpoint_id: server.local_endpoint_id(),
            authority: make_authority("sat-srv"),
        })
        .expect("admit server");

    let target = server.explicit_target();
    let ingress = server.spawn_bounded_ingress(FaultMode::Normal);

    let r_a = peer_a
        .send_request(&target, MeshFrameSequence::new(1), b"hold-slot-1", MeshTickMs::new(10))
        .await
        .expect("peer A admitted");
    assert_eq!(r_a.verdict.outcome, DeliveryOutcome::Delivered);

    let r_b = peer_b.send_request(&target, MeshFrameSequence::new(1), b"excess-peer", MeshTickMs::new(20)).await;
    assert!(r_b.is_err(), "connection exceeding max_ingress_connections semaphore must be refused");

    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    let stats = ingress.stats();
    assert_eq!(stats.accepted_connections, 1);
    assert!(stats.rejected_saturated_connections >= 1);

    ingress.shutdown().await;
    peer_b.close().await;
    peer_a.close().await;
    server.close().await;
}

#[tokio::test]
async fn slow_peer_does_not_head_of_line_block_healthy_peers() {
    let (server, slow_peer) = bind_admitted_pair(AdmittedPairSpec {
        srv_seed: 0x71,
        cli_seed: 0x72,
        max_conns: 4,
        io_timeout_ms: 3_000,
    })
    .await;
    let peer_b = std::sync::Arc::new(bind_extra_client(&server, 0x73, "hol-b").await);
    let peer_c = std::sync::Arc::new(bind_extra_client(&server, 0x74, "hol-c").await);

    let target = server.explicit_target();
    let ingress = server.spawn_bounded_ingress(FaultMode::Normal);

    let srv_addr =
        iroh::EndpointAddr::from_parts(server.local_endpoint_id(), [iroh::TransportAddr::Ip(server.local_addr())]);
    let slow_conn = slow_peer
        .endpoint()
        .connect(srv_addr, MESH_POOL_V2_ALPN.as_bytes())
        .await
        .expect("slow peer connects");
    let (_stalled_send, _stalled_recv) = slow_conn.open_bi().await.expect("slow peer opens stalled stream");

    let start = std::time::Instant::now();
    let (tb, tc) = (target.clone(), target.clone());
    let (pb, pc) = (std::sync::Arc::clone(&peer_b), std::sync::Arc::clone(&peer_c));
    let (rb, rc) = tokio::join!(
        pb.send_request(&tb, MeshFrameSequence::new(1), b"healthy-b", MeshTickMs::new(10)),
        pc.send_request(&tc, MeshFrameSequence::new(1), b"healthy-c", MeshTickMs::new(11)),
    );
    let elapsed = start.elapsed();
    assert_eq!(rb.expect("peer B succeeds").verdict.outcome, DeliveryOutcome::Delivered);
    assert_eq!(rc.expect("peer C succeeds").verdict.outcome, DeliveryOutcome::Delivered);
    assert!(elapsed < std::time::Duration::from_millis(2_000));

    drop(_stalled_send);
    drop(_stalled_recv);
    slow_conn.close(0u32.into(), b"done");
    ingress.shutdown().await;
    slow_peer.close().await;
    server.close().await;
}

async fn bind_extra_client(server: &IrohPeerMesh, seed: u8, tag: &str) -> IrohPeerMesh {
    let client = IrohPeerMesh::bind(loopback_zero(), make_capability(seed, tag), direct_lan_config(4, 3_000), None)
        .await
        .expect("bind extra client");
    server
        .admit_peer(PeerAdmission {
            endpoint_id: client.local_endpoint_id(),
            authority: make_authority(tag),
        })
        .expect("admit extra client");
    client
        .admit_peer(PeerAdmission {
            endpoint_id: server.local_endpoint_id(),
            authority: make_authority("srv"),
        })
        .expect("admit server");
    client
}
