#[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
use super::*;

#[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
#[tokio::test]
async fn no_reqwest_fails_closed_on_self_hosted_relay_and_rejects_unauthorized_peer() -> Result<(), String> {
    let key = crate::protocol::ClusterKey::from_secret(&[0x33_u8; 32]).map_err(|e| e.to_string())?;
    let wrong_key = crate::protocol::ClusterKey::from_secret(&[0x99_u8; 32]).map_err(|e| e.to_string())?;
    let addr_a = free_udp_addr()?;
    let addr_b = free_udp_addr()?;
    let peers = std::collections::BTreeMap::from([("node-a".to_owned(), addr_a), ("node-b".to_owned(), addr_b)]);

    // 1. SelfHosted relay policy MUST fail closed when built without `iroh-relay`.
    let relay_policy =
        MeshRelayPolicy::self_hosted(vec!["https://relay.aspen.internal".to_owned()]).map_err(|e| e.to_string())?;
    let relay_err = IrohPeerTransport::bind_with_relay_policy(PeerTransportBindConfig {
        node_id: "node-a",
        bind_addr: addr_a,
        peer_addrs: &peers,
        key: key.clone(),
        relay_policy: &relay_policy,
        pool_limits: PeerPoolLimits::default(),
        isolated: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        shutdown: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    })
    .await;
    assert!(
        matches!(relay_err, Err(crate::member::NodeError::Config(ref msg)) if msg.contains("iroh-relay")),
        "expected fail-closed Config error for relay policy under no-reqwest, got: {relay_err:?}"
    );

    // 2. Unauthorized peer with different cluster key MUST be rejected at TLS handshake.
    let (tx_b, _rx_b) = bind_test_transport("node-b", addr_b, &peers, key).await?;
    let (tx_rogue, _rx_rogue) = bind_test_transport("node-a", addr_a, &peers, wrong_key).await?;
    let send_err = tx_rogue
        .send_frame_with_digest_ack(
            &sample_frame(
                FrameEndpoints {
                    from: "node-a",
                    to: "node-b",
                },
                1,
            ),
            std::time::Duration::from_secs(2),
        )
        .await;
    assert!(send_err.is_err(), "rogue cluster key must fail closed during direct-QUIC handshake");

    tx_rogue.close().await;
    tx_b.close().await;
    Ok(())
}

#[cfg(all(feature = "pq-kex", not(feature = "iroh-relay")))]
#[tokio::test]
async fn pq_kex_enforces_ml_kem_handshake_over_direct_quic() -> Result<(), String> {
    let key = crate::protocol::ClusterKey::from_secret(&[0x55_u8; 32]).map_err(|e| e.to_string())?;
    let addr_a = free_udp_addr()?;
    let addr_b = free_udp_addr()?;
    let peers = std::collections::BTreeMap::from([("node-a".to_owned(), addr_a), ("node-b".to_owned(), addr_b)]);
    let (tx_a, _rx_a) = bind_test_transport("node-a", addr_a, &peers, key.clone()).await?;
    let (tx_b, mut rx_b) = bind_test_transport("node-b", addr_b, &peers, key).await?;

    tx_a.send_frame_with_digest_ack(
        &sample_frame(
            FrameEndpoints {
                from: "node-a",
                to: "node-b",
            },
            7,
        ),
        std::time::Duration::from_secs(3),
    )
    .await
    .map_err(|e| format!("strict-PQ direct QUIC send failed: {e}"))?;
    let recv = tokio::time::timeout(std::time::Duration::from_secs(3), rx_b.recv())
        .await
        .map_err(|_| "timed out waiting for strict-PQ frame".to_owned())?
        .ok_or_else(|| "receiver closed before strict-PQ frame arrived".to_owned())?;
    assert_eq!(recv.envelope.from, "node-a");
    assert_eq!(recv.envelope.to, "node-b");

    tx_a.close().await;
    tx_b.close().await;
    Ok(())
}
