use super::*;

fn free_udp_addr() -> Result<std::net::SocketAddr, String> {
    let sock =
        std::net::UdpSocket::bind(std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0))
            .map_err(|e| e.to_string())?;
    sock.local_addr().map_err(|e| e.to_string())
}

fn sample_frame(from: &str, to: &str, term: u64) -> crate::protocol::RuntimeFrame {
    crate::protocol::RuntimeFrame {
        envelope: molten_raft_core::model::ReplicaMessageEnvelope {
            group_binding_ref: crate::naming::labeled_ref("group", "pool-test"),
            service_generation: 1,
            from: from.to_owned(),
            to: to.to_owned(),
            message: molten_raft_core::model::Message::TimeoutNow {
                term,
                leader_id: from.to_owned(),
                config_epoch: 1,
                fencing_epoch: 1,
            },
        },
        command_payloads: std::collections::BTreeMap::new(),
        snapshot_bytes: None,
        sender_seeded: true,
        bootstrap_seed: false,
        genesis_seed: None,
    }
}

#[test]
fn mesh_relay_policy_rejects_invalid_and_admits_https_urls() -> Result<(), String> {
    assert!(!MeshRelayPolicy::disabled().is_enabled());
    assert!(matches!(
        MeshRelayPolicy::disabled().to_iroh_relay_mode().map_err(|e| e.to_string())?,
        iroh::RelayMode::Disabled
    ));

    let admitted = MeshRelayPolicy::self_hosted(vec![
        "https://relay.aspen.internal/".to_owned(),
        "https://relay2.aspen.internal:8443/mesh-relay-v1".to_owned(),
    ])
    .map_err(|e| e.to_string())?;
    assert!(admitted.is_enabled());
    assert_eq!(admitted.relay_urls().len(), 2);
    assert!(matches!(admitted.to_iroh_relay_mode().map_err(|e| e.to_string())?, iroh::RelayMode::Custom(_)));

    assert!(MeshRelayPolicy::self_hosted(Vec::new()).is_err());
    for bad in [
        "",
        "http://relay.aspen.internal",
        "HTTPS://relay.aspen.internal",
        "ws://relay.aspen.internal",
        "https://",
        "https://user:pass@relay.aspen.internal",
        "https://relay.aspen.internal?k=v",
        "https://relay.aspen.internal#frag",
        "https://relay.aspen.internal:0",
        "https://relay.aspen.internal/../escape",
        "https://relay.aspen.internal/%2e%2e/escape",
        "https://relay.aspen.internal/%2Fescape",
        "https://999.999.999.999",
        "https://127.0.0.256:8443",
        "https://bad host.internal",
    ] {
        assert!(
            MeshRelayPolicy::self_hosted(vec![bad.to_owned()]).is_err(),
            "expected {bad:?} to be rejected fail-closed"
        );
    }

    // Case-insensitive hostnames canonicalize to lowercase and reject duplicates fail-closed.
    assert!(
        MeshRelayPolicy::self_hosted(vec![
            "https://Relay.Aspen.Internal/".to_owned(),
            "https://relay.aspen.internal".to_owned(),
        ])
        .is_err(),
        "case-insensitive duplicate relay URLs must fail closed"
    );

    // Direct struct bypass must still fail closed in `to_iroh_relay_mode`.
    let forged = MeshRelayPolicy::SelfHosted {
        relay_urls: vec!["http://insecure.aspen.internal".to_owned()],
    };
    assert!(forged.to_iroh_relay_mode().is_err());

    // Zero or out-of-range PeerPoolLimits must fail closed in validate() and PeerConnectionPool::new().
    let counters = std::sync::Arc::new(TransportCounters::default());
    for bad_limits in [
        PeerPoolLimits {
            max_peers: 0,
            ..PeerPoolLimits::default()
        },
        PeerPoolLimits {
            max_streams_per_connection: 0,
            ..PeerPoolLimits::default()
        },
        PeerPoolLimits {
            max_concurrent_bidi_streams: 0,
            ..PeerPoolLimits::default()
        },
        PeerPoolLimits {
            max_concurrent_uni_streams: 0,
            ..PeerPoolLimits::default()
        },
        PeerPoolLimits {
            idle_timeout: std::time::Duration::ZERO,
            ..PeerPoolLimits::default()
        },
    ] {
        assert!(bad_limits.validate().is_err(), "expected {bad_limits:?} to fail closed");
        assert!(
            PeerConnectionPool::new(bad_limits, std::sync::Arc::clone(&counters)).is_err(),
            "expected PeerConnectionPool::new({bad_limits:?}) to fail closed"
        );
    }

    // Compact digest ACK verification checks constant-time BLAKE3 match.
    let payload = b"raft-frame-payload";
    let ack = compute_compact_digest_ack(payload);
    verify_compact_digest_ack(payload, &ack).map_err(|e| e.to_string())?;
    let mut tampered = ack;
    if let Some(first) = tampered.first_mut() {
        *first ^= 0xFF;
    }
    assert!(verify_compact_digest_ack(payload, &tampered).is_err());
    assert!(verify_compact_digest_ack(payload, &ack[..16]).is_err());
    Ok(())
}

#[tokio::test]
async fn pooled_raft_transport_reuses_connections_evicts_broken_and_verifies_digest_ack() -> Result<(), String> {
    let key = crate::protocol::ClusterKey::from_secret(&[0x55_u8; 32]).map_err(|e| e.to_string())?;
    let addr_a = free_udp_addr()?;
    let addr_b = free_udp_addr()?;
    let mut peers = std::collections::BTreeMap::new();
    peers.insert("node-a".to_owned(), addr_a);
    peers.insert("node-b".to_owned(), addr_b);

    // Zero pool limits must be rejected fail-closed before binding any socket.
    let zero_limits = PeerPoolLimits {
        max_peers: 0,
        ..PeerPoolLimits::default()
    };
    assert!(
        IrohRaftTransport::bind_with_relay_policy(RaftTransportBindConfig {
            node_id: "node-a",
            bind_addr: addr_a,
            peer_addrs: &peers,
            key: key.clone(),
            relay_policy: &MeshRelayPolicy::Disabled,
            pool_limits: zero_limits,
            isolated: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            shutdown: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
        .await
        .is_err(),
        "zero max_peers must fail closed at bind_with_relay_policy"
    );

    let (tx_a, _rx_a) = IrohRaftTransport::bind_with_relay_policy(RaftTransportBindConfig {
        node_id: "node-a",
        bind_addr: addr_a,
        peer_addrs: &peers,
        key: key.clone(),
        relay_policy: &MeshRelayPolicy::Disabled,
        pool_limits: PeerPoolLimits::default(),
        isolated: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        shutdown: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    })
    .await
    .map_err(|e| e.to_string())?;

    let (tx_b, mut rx_b) = IrohRaftTransport::bind_with_relay_policy(RaftTransportBindConfig {
        node_id: "node-b",
        bind_addr: addr_b,
        peer_addrs: &peers,
        key: key.clone(),
        relay_policy: &MeshRelayPolicy::Disabled,
        pool_limits: PeerPoolLimits::default(),
        isolated: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        shutdown: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    })
    .await
    .map_err(|e| e.to_string())?;

    // Send 5 frames over the pooled bi-stream path; expect 1 QUIC handshake + 4 pool hits!
    for term in 1..=5_u64 {
        let frame = sample_frame("node-a", "node-b", term);
        let encoded = crate::protocol::encode_frame(&key, &frame).map_err(|e| e.to_string())?;
        let ack = tx_a
            .send_frame_with_digest_ack(&frame, std::time::Duration::from_secs(5))
            .await
            .map_err(|e| e.to_string())?;
        assert_eq!(ack, compute_compact_digest_ack(&encoded));
        let received = tokio::time::timeout(std::time::Duration::from_secs(5), rx_b.recv())
            .await
            .map_err(|_| "timed out waiting for ingress frame".to_owned())?
            .ok_or_else(|| "ingress channel closed".to_owned())?;
        assert_eq!(received.envelope.from, "node-a");
    }

    assert_eq!(tx_a.counters().handshakes_completed.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(tx_a.counters().pool_hits.load(std::sync::atomic::Ordering::Relaxed), 4);
    assert_eq!(tx_a.counters().digest_acks_verified.load(std::sync::atomic::Ordering::Relaxed), 5);

    // Simulate broken/evicted connection -> next frame cleanly reconnects.
    let peer_b_id = key.derive_iroh_endpoint_id("node-b");
    assert!(tx_a.connection_pool().evict_peer(&peer_b_id).await);
    let frame6 = sample_frame("node-a", "node-b", 6);
    let _ack6 = tx_a
        .send_frame_with_digest_ack(&frame6, std::time::Duration::from_secs(5))
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(tx_a.counters().handshakes_completed.load(std::sync::atomic::Ordering::Relaxed), 2);
    assert!(tx_a.counters().pool_evictions.load(std::sync::atomic::Ordering::Relaxed) >= 1);
    assert_eq!(tx_a.counters().digest_acks_verified.load(std::sync::atomic::Ordering::Relaxed), 6);

    tx_a.close().await;
    tx_b.close().await;
    Ok(())
}
