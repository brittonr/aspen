use super::super::*;
use super::*;

fn test_capability(seed: u8, tag: &str) -> EndpointCapability {
    let cap_ref = format!("blake3:{}", blake3::hash(tag.as_bytes()).to_hex());
    EndpointCapability::from_secret_bytes([seed; IROH_SECRET_KEY_BYTES], cap_ref).expect("test capability")
}

#[tokio::test]
async fn mesh_pool_reuses_live_connection_across_frames_with_compact_digest_ack() {
    let server_cap = test_capability(0x11, "mesh-pool-server");
    let client_cap = test_capability(0x22, "mesh-pool-client");
    let bind_zero = std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);

    let server = MeshPoolServer::bind(bind_zero, server_cap, MeshPoolConfig::default())
        .await
        .expect("bind pool server");
    let client = MeshPoolClient::bind(bind_zero, client_cap, MeshPoolConfig::default())
        .await
        .expect("bind pool client");

    const FRAME_COUNT: usize = 6;
    let target = server.target();
    let client_id = client.endpoint_id();

    let server_task = tokio::spawn(async move {
        let frames = server
            .serve_one_connection(client_id, FRAME_COUNT as u64, std::time::Duration::from_secs(5))
            .await
            .expect("serve pooled connection");
        let conns = server.accepted_connections();
        let acked = server.frames_acked();
        server.close().await;
        (frames, conns, acked)
    });

    let expected_payloads: [Vec<u8>; FRAME_COUNT] =
        std::array::from_fn(|idx| format!("pooled-frame-payload-{idx}-{}", "x".repeat(512)).into_bytes());
    for payload in &expected_payloads {
        let digest = client.send_frame_with_digest_ack(&target, payload).await.expect("send pooled frame");
        assert_eq!(digest, *blake3::hash(payload).as_bytes());
    }

    let stats = client.stats().await;
    assert_eq!(stats.handshakes_completed, 1, "must perform only 1 QUIC handshake across {FRAME_COUNT} frames");
    assert_eq!(stats.pool_misses, 1);
    assert_eq!(stats.pool_hits, (FRAME_COUNT - 1) as u64, "subsequent frames must reuse cached connection");
    assert_eq!(stats.digest_acks_verified, FRAME_COUNT as u64);
    assert_eq!(stats.digest_acks_rejected, 0);

    client.close().await;
    let (received, accepted_conns, acked) = server_task.await.expect("server join");
    assert_eq!(accepted_conns, 1, "server must accept exactly 1 persistent QUIC connection");
    assert_eq!(acked, FRAME_COUNT as u64);
    assert_eq!(received.as_slice(), expected_payloads.as_slice());
}

#[tokio::test]
async fn mesh_pool_evicts_and_reconnects_after_broken_or_rotated_connection() {
    let server_cap = test_capability(0x33, "mesh-pool-reconnect-server");
    let client_cap = test_capability(0x44, "mesh-pool-reconnect-client");
    let bind_zero = std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);

    // Set max_streams_per_connection = 2 to test bounded stream rotation AND explicit eviction.
    let client_cfg = MeshPoolConfig {
        max_streams_per_connection: 2,
        ..MeshPoolConfig::default()
    };
    let server = MeshPoolServer::bind(bind_zero, server_cap, MeshPoolConfig::default())
        .await
        .expect("bind pool server");
    let client = MeshPoolClient::bind(bind_zero, client_cap, client_cfg).await.expect("bind pool client");

    let target = server.target();
    let client_id = client.endpoint_id();

    let server_task = tokio::spawn(async move {
        // Serve 3 separate connections: 2 frames on conn 1 (rotates after cap), 1 frame on conn 2
        // (evicted), 1 frame on conn 3.
        let c1 = server
            .serve_one_connection(client_id, 2, std::time::Duration::from_secs(5))
            .await
            .expect("serve conn 1");
        let c2 = server
            .serve_one_connection(client_id, 1, std::time::Duration::from_secs(5))
            .await
            .expect("serve conn 2");
        let c3 = server
            .serve_one_connection(client_id, 1, std::time::Duration::from_secs(5))
            .await
            .expect("serve conn 3");
        let conns = server.accepted_connections();
        server.close().await;
        (c1, c2, c3, conns)
    });

    // Frames 1 & 2 share connection #1.
    let _ = client.send_frame_with_digest_ack(&target, b"frame-1").await.expect("frame 1");
    let _ = client.send_frame_with_digest_ack(&target, b"frame-2").await.expect("frame 2");
    let stats_mid = client.stats().await;
    assert_eq!(stats_mid.handshakes_completed, 1);
    assert_eq!(stats_mid.pool_hits, 1);

    // Frame 3 hits max_streams_per_connection=2 -> evicts & reconnects cleanly on connection #2.
    let _ = client.send_frame_with_digest_ack(&target, b"frame-3").await.expect("frame 3");
    let stats_rot = client.stats().await;
    assert_eq!(stats_rot.handshakes_completed, 2);
    assert!(stats_rot.evictions >= 1);
    assert!(stats_rot.reconnects >= 1);

    // Explicit eviction simulating broken connection -> frame 4 reconnects cleanly on connection #3.
    assert!(client.evict_peer(&target.endpoint_id).await);
    let _ = client.send_frame_with_digest_ack(&target, b"frame-4").await.expect("frame 4");
    let stats_end = client.stats().await;
    assert_eq!(stats_end.handshakes_completed, 3);
    assert_eq!(stats_end.digest_acks_verified, 4);

    client.close().await;
    let (c1, c2, c3, conns) = server_task.await.expect("server join");
    assert_eq!(conns, 3);
    assert_eq!(c1.len(), 2);
    assert_eq!(c2.len(), 1);
    assert_eq!(c3.len(), 1);
}

#[test]
fn resolve_iroh_relay_mode_admits_https_and_rejects_invalid_policies() {
    assert!(matches!(
        resolve_iroh_relay_mode(&molten_transport_fabric::transport::MeshRelayPolicy::Disabled).expect("disabled"),
        iroh::RelayMode::Disabled
    ));

    let valid = molten_transport_fabric::transport::MeshRelayPolicy::self_hosted(vec![
        "https://relay.aspen.example:8443".to_owned(),
    ])
    .expect("valid https policy");
    let mode = resolve_iroh_relay_mode(&valid).expect("custom relay mode");
    assert!(matches!(mode, iroh::RelayMode::Custom(_)));

    let unvalidated_http = molten_transport_fabric::transport::MeshRelayPolicy::SelfHosted {
        relay_urls: vec!["http://relay.aspen.example".to_owned()],
    };
    assert!(resolve_iroh_relay_mode(&unvalidated_http).is_err(), "http:// must fail closed");

    let unvalidated_empty = molten_transport_fabric::transport::MeshRelayPolicy::SelfHosted { relay_urls: Vec::new() };
    assert!(resolve_iroh_relay_mode(&unvalidated_empty).is_err(), "empty relay_urls must fail closed");
}
