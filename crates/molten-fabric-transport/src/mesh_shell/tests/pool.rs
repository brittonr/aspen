// r[verify molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;

#[tokio::test]
async fn multiplexes_streams_with_compact_ack_and_write_only_boundary() {
    let (server, client) = bind_admitted_pair(AdmittedPairSpec {
        srv_seed: 0x11,
        cli_seed: 0x12,
        max_conns: 4,
        io_timeout_ms: 3_000,
    })
    .await;
    let target = server.explicit_target();
    let ingress = server.spawn_bounded_ingress(FaultMode::Normal);

    for seq in 0..5u64 {
        let payload = format!("multiplexed-frame-{seq}").into_bytes();
        let receipt = client
            .send_request(&target, MeshFrameSequence::new(seq), &payload, MeshTickMs::new(100 + seq))
            .await
            .expect("send request");
        assert_eq!(receipt.verdict.outcome, DeliveryOutcome::Delivered);
        assert_eq!(receipt.verdict.boundary, Some(AckBoundaryClaim::TransportWriteOnly));
        assert!(!AckBoundaryClaim::TransportWriteOnly.is_durable_application_commit());
        assert_eq!(receipt.verdict.anomaly, None);
        assert_eq!(receipt.is_connection_reused, seq > 0);
    }

    let snap = client.snapshot().await.expect("snapshot");
    assert_eq!(snap.handshakes_completed, 1, "single QUIC handshake reused");
    assert_eq!(snap.pool_hits, 4);
    assert_eq!(snap.pending_ack_streams, 0);

    ingress.shutdown().await;
    client.close().await;
    server.close().await;
}

#[tokio::test]
async fn sibling_stream_cancellation_isolates_cancelled_stream_from_healthy_siblings() {
    let (server, client_raw) = bind_admitted_pair(AdmittedPairSpec {
        srv_seed: 0x31,
        cli_seed: 0x32,
        max_conns: 4,
        io_timeout_ms: 3_000,
    })
    .await;
    let client = std::sync::Arc::new(client_raw);
    let target = server.explicit_target();
    let ingress = server.spawn_bounded_ingress(FaultMode::DelayBeforeAckMs(150));

    let warm = client
        .send_request(&target, MeshFrameSequence::new(0), b"warm-conn", MeshTickMs::new(10))
        .await
        .expect("warm");
    assert_eq!(warm.verdict.outcome, DeliveryOutcome::Delivered);

    let (c1, t1) = (std::sync::Arc::clone(&client), target.clone());
    let s1 = tokio::spawn(async move {
        c1.send_request(&t1, MeshFrameSequence::new(1), b"sibling-cancel", MeshTickMs::new(20)).await
    });
    let (c2, t2) = (std::sync::Arc::clone(&client), target.clone());
    let s2 = tokio::spawn(async move {
        c2.send_request(&t2, MeshFrameSequence::new(2), b"healthy-a", MeshTickMs::new(21)).await
    });
    let (c3, t3) = (std::sync::Arc::clone(&client), target.clone());
    let s3 = tokio::spawn(async move {
        c3.send_request(&t3, MeshFrameSequence::new(3), b"healthy-b", MeshTickMs::new(22)).await
    });

    tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    let pending = client.pending_stream_ids().await;
    assert!(!pending.is_empty(), "expected concurrent streams in flight");
    let cancel_verdict = client.cancel_inflight_stream(pending[0]).await.expect("cancel one stream");
    assert_eq!(cancel_verdict.outcome, DeliveryOutcome::Uncertain);
    assert_eq!(cancel_verdict.anomaly, Some(AckAnomaly::CancelledAfterPossibleSubmission));

    let r1 = s1.await.expect("join s1").expect("s1 receipt");
    let r2 = s2.await.expect("join s2").expect("s2 receipt");
    let r3 = s3.await.expect("join s3").expect("s3 receipt");
    let receipts = [&r1, &r2, &r3];
    assert_eq!(receipts.iter().filter(|r| r.verdict.outcome == DeliveryOutcome::Delivered).count(), 2);
    assert_eq!(receipts.iter().filter(|r| r.verdict.outcome == DeliveryOutcome::Uncertain).count(), 1);
    assert_eq!(client.snapshot().await.expect("snap").handshakes_completed, 1);

    ingress.shutdown().await;
    server.close().await;
}

#[tokio::test]
async fn generation_rotation_fences_prior_connections_and_heartbeat_earns_zero_quorum() {
    let (server, client) = bind_admitted_pair(AdmittedPairSpec {
        srv_seed: 0x51,
        cli_seed: 0x52,
        max_conns: 4,
        io_timeout_ms: 3_000,
    })
    .await;
    let target = server.explicit_target();
    let ingress = server.spawn_bounded_ingress(FaultMode::Normal);

    let r1 = client
        .send_request(&target, MeshFrameSequence::new(1), b"gen-1-frame", MeshTickMs::new(100))
        .await
        .expect("gen 1 request");
    assert_eq!(r1.verdict.outcome, DeliveryOutcome::Delivered);
    assert_eq!(r1.generation.get(), 1);

    let hb = client
        .send_heartbeat(&target, MeshFrameSequence::new(1), MeshTickMs::new(110))
        .await
        .expect("send heartbeat");
    assert!(!hb.quorum_verdict.is_quorum_ack_credit());
    assert!(!hb.quorum_verdict.can_carry_consensus_reply());
    for role in [
        ConsensusQuorumRole::RaftVote,
        ConsensusQuorumRole::RaftAppendEntries,
        ConsensusQuorumRole::RaftInstallSnapshot,
        ConsensusQuorumRole::ReadIndexProbe,
    ] {
        assert!(
            !evaluate_stream_quorum_eligibility(MeshStreamKind::UnidirectionalHeartbeat, role).is_quorum_ack_credit()
        );
    }

    let gen2 = MeshGeneration::new(2).expect("gen 2");
    let client_rot = client.rotate_generation(gen2).await.expect("rotate client");
    let _server_rot = server.rotate_generation(gen2).await.expect("rotate server");
    assert_eq!(client_rot.closed_idle_keys.len(), 1);

    let r2 = client
        .send_request(&target, MeshFrameSequence::new(2), b"gen-2-frame", MeshTickMs::new(200))
        .await
        .expect("gen 2 request");
    assert_eq!(r2.verdict.outcome, DeliveryOutcome::Delivered);
    assert_eq!(r2.generation.get(), 2);
    assert_eq!(client.snapshot().await.expect("snap").handshakes_completed, 2);

    ingress.shutdown().await;
    client.close().await;
    server.close().await;
}
