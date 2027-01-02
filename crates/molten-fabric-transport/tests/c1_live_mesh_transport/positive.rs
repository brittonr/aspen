//! Distinct-process positive tests for `molten/mesh-pool/2` multiplexed framing,
//! sibling-stream cancellation isolation, slow-peer isolation, and saturation refusal.

// r[verify molten.fabric_transport.pooled_multiplexed_mesh]
// r[verify molten.fabric_transport.bounded_concurrent_ingress]

use super::support::*;
use super::worker::*;

async fn send_mux_frame(
    cli: std::sync::Arc<molten_fabric_transport::mesh_shell::IrohPeerMesh>,
    tgt: molten_fabric_transport::mesh_shell::PeerTargetAddr,
    seq: u64,
) -> TestResult<bool> {
    let body = format!("distinct-proc-mux-frame-{seq}").into_bytes();
    let rcpt = cli
        .send_request(
            &tgt,
            molten_fabric_transport::MeshFrameSequence::new(seq),
            &body,
            molten_fabric_transport::MeshTickMs::new(u64::saturating_add(10, seq)),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(rcpt.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);
    assert_eq!(rcpt.verdict.boundary, Some(molten_fabric_transport::AckBoundaryClaim::TransportWriteOnly));
    assert_eq!(rcpt.verdict.anomaly, None);
    Ok(rcpt.is_connection_reused)
}

async fn run_concurrent_multiplexed_streams(
    client: &std::sync::Arc<molten_fabric_transport::mesh_shell::IrohPeerMesh>,
    target: &molten_fabric_transport::mesh_shell::PeerTargetAddr,
) -> TestResult<u64> {
    let mut tasks = tokio::task::JoinSet::new();
    for seq in 1..=16u64 {
        tasks.spawn(send_mux_frame(std::sync::Arc::clone(client), target.clone(), seq));
    }
    let mut reused_count = 0u64;
    let mut join_err = None;
    while let Some(res) = tasks.join_next().await {
        match res {
            Ok(Ok(is_reused)) => {
                if is_reused {
                    reused_count = reused_count.saturating_add(1);
                }
            }
            Ok(Err(err)) => return Err(err),
            Err(err) => {
                join_err = Some(err);
                break;
            }
        }
    }
    if let Some(err) = join_err {
        return Err(err.to_string());
    }
    debug_assert!(reused_count <= 16);
    debug_assert!(tasks.is_empty());
    Ok(reused_count)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_multiplexed_framing_stream_isolation_and_non_quorum_heartbeat() -> TestResult<()> {
    let dir = TempDirGuard::new(&std::env::temp_dir(), "c1-pos-mux")?;
    let child_cfg = default_child_cfg(dir.path(), 0x11, "mux-srv", vec![0x12], ChildFaultSpec::Normal);
    let server = spawn_child_server(dir.path(), child_cfg).await?;
    let client =
        std::sync::Arc::new(bind_client_mesh(0x12, "mux-cli", direct_lan_config(DirectLanSpec::STANDARD)?).await?);
    client.admit_peer(admit_entry(server.endpoint_id, "mux-srv")).map_err(|e| e.to_string())?;
    let target = server.target();

    let warm = client
        .send_request(
            &target,
            molten_fabric_transport::MeshFrameSequence::new(0),
            b"warm-frame",
            molten_fabric_transport::MeshTickMs::new(10),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(warm.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);
    assert!(!warm.is_connection_reused);

    let reused_count = run_concurrent_multiplexed_streams(&client, &target).await?;
    let hb = client
        .send_heartbeat(
            &target,
            molten_fabric_transport::MeshFrameSequence::new(99),
            molten_fabric_transport::MeshTickMs::new(50),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert!(!hb.quorum_verdict.is_quorum_ack_credit());
    assert!(!hb.quorum_verdict.can_carry_consensus_reply());

    let snap = client.snapshot().await.map_err(|e| e.to_string())?;
    assert_eq!(snap.handshakes_completed, 1);
    assert_eq!(reused_count, 16);
    assert_eq!(snap.pending_ack_streams, 0);

    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let srv_pid = server.ready.pid;
    let stats = server.stop_and_collect_stats().await?;
    assert_eq!(stats.frames_acked, 17);
    assert!(stats.heartbeats_received >= 1);

    let receipt = LiveTestReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "distinct_process_multiplexed_framing_and_non_quorum_heartbeat",
        initial_state: serde_json::json!({
            "parent_pid": std::process::id(),
            "child_pid": srv_pid,
            "alpn": molten_fabric_transport::MESH_POOL_V2_ALPN,
            "concurrent_streams": 16,
        }),
        planted_fault: "none",
        observed_outcome: serde_json::json!({
            "handshakes_completed": snap.handshakes_completed,
            "reused_streams": reused_count,
            "frames_acked": stats.frames_acked,
            "heartbeats_received": stats.heartbeats_received,
            "heartbeat_quorum_credit": hb.quorum_verdict.is_quorum_ack_credit(),
        }),
        pass_predicate: "distinct_pid && handshakes == 1 && frames_acked == 17 && !heartbeat_quorum_credit",
        passed: srv_pid != std::process::id()
            && snap.handshakes_completed == 1
            && stats.frames_acked == 17
            && stats.heartbeats_received >= 1,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    std::sync::Arc::try_unwrap(client).map_err(|_| "client still shared".to_owned())?.close().await;
    Ok(())
}

async fn verify_sibling_stream_cancellation(
    client: &std::sync::Arc<molten_fabric_transport::mesh_shell::IrohPeerMesh>,
    target: &molten_fabric_transport::mesh_shell::PeerTargetAddr,
) -> TestResult<molten_fabric_transport::DeliveryOutcome> {
    let warm = client
        .send_request(
            target,
            molten_fabric_transport::MeshFrameSequence::new(0),
            b"warm",
            molten_fabric_transport::MeshTickMs::new(1),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(warm.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);

    let (c1, t1) = (std::sync::Arc::clone(client), target.clone());
    let s1 = tokio::spawn(async move {
        c1.send_request(
            &t1,
            molten_fabric_transport::MeshFrameSequence::new(1),
            b"cancel-me",
            molten_fabric_transport::MeshTickMs::new(2),
        )
        .await
    });
    let (c2, t2) = (std::sync::Arc::clone(client), target.clone());
    let s2 = tokio::spawn(async move {
        c2.send_request(
            &t2,
            molten_fabric_transport::MeshFrameSequence::new(2),
            b"healthy-sibling",
            molten_fabric_transport::MeshTickMs::new(3),
        )
        .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    let pending = client.pending_stream_ids().await;
    let target_stream = *pending.first().ok_or_else(|| "expected pending inflight stream".to_owned())?;
    let cancel_verdict = client.cancel_inflight_stream(target_stream).await.map_err(|e| e.to_string())?;
    assert_eq!(cancel_verdict.outcome, molten_fabric_transport::DeliveryOutcome::Uncertain);
    assert_eq!(cancel_verdict.anomaly, Some(molten_fabric_transport::AckAnomaly::CancelledAfterPossibleSubmission));

    let r1 = s1.await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let r2 = s2.await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let outcomes = [r1.verdict.outcome, r2.verdict.outcome];
    assert_eq!(outcomes.iter().filter(|&&o| o == molten_fabric_transport::DeliveryOutcome::Delivered).count(), 1);
    assert_eq!(outcomes.iter().filter(|&&o| o == molten_fabric_transport::DeliveryOutcome::Uncertain).count(), 1);
    Ok(cancel_verdict.outcome)
}

async fn verify_slow_peer_and_saturation(
    server: &SpawnedChildServer,
    client: &molten_fabric_transport::mesh_shell::IrohPeerMesh,
    target: &molten_fabric_transport::mesh_shell::PeerTargetAddr,
) -> TestResult<(bool, bool)> {
    let slow_ep = bind_raw_endpoint(0x17).await?;
    let slow_conn = slow_ep
        .connect(server.endpoint_addr(), molten_fabric_transport::MESH_POOL_V2_ALPN.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    let (_stalled_send, _stalled_recv) = slow_conn.open_bi().await.map_err(|e| e.to_string())?;

    let healthy_after = client
        .send_request(
            target,
            molten_fabric_transport::MeshFrameSequence::new(3),
            b"unblocked",
            molten_fabric_transport::MeshTickMs::new(4),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(healthy_after.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);

    let excess_peer = bind_client_mesh(
        0x18,
        "iso-cli-c",
        direct_lan_config(DirectLanSpec {
            max_per_peer_ops: 8,
            io_timeout_ms: 500,
            ..DirectLanSpec::STANDARD
        })?,
    )
    .await?;
    excess_peer.admit_peer(admit_entry(server.endpoint_id, "iso-srv")).map_err(|e| e.to_string())?;
    let sat_res = excess_peer
        .send_request(
            target,
            molten_fabric_transport::MeshFrameSequence::new(1),
            b"saturated",
            molten_fabric_transport::MeshTickMs::new(5),
        )
        .await;
    let is_excess_refused = matches!(
        sat_res,
        Err(molten_fabric_transport::mesh_shell::FrameError::TransportIo(_)
            | molten_fabric_transport::mesh_shell::FrameError::Timeout(_)
            | molten_fabric_transport::mesh_shell::FrameError::Saturated)
    );
    assert!(
        is_excess_refused,
        "3rd connection beyond max_ingress_connections=2 must be refused, got {sat_res:?}"
    );

    drop(_stalled_send);
    drop(_stalled_recv);
    slow_conn.close(0u32.into(), b"done");
    slow_ep.close().await;
    excess_peer.close().await;
    Ok((
        healthy_after.verdict.outcome == molten_fabric_transport::DeliveryOutcome::Delivered,
        is_excess_refused,
    ))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_sibling_cancellation_and_slow_peer_backpressure_isolation() -> TestResult<()> {
    let dir = TempDirGuard::new(&std::env::temp_dir(), "c1-pos-iso")?;
    let mut cfg =
        default_child_cfg(dir.path(), 0x15, "iso-srv", vec![0x16, 0x17, 0x18], ChildFaultSpec::DelayBeforeAckMs(160));
    cfg.max_ingress_connections = 2;
    let server = spawn_child_server(dir.path(), cfg).await?;
    let target = server.target();

    let client =
        std::sync::Arc::new(bind_client_mesh(0x16, "iso-cli-a", direct_lan_config(DirectLanSpec::STANDARD)?).await?);
    client.admit_peer(admit_entry(server.endpoint_id, "iso-srv")).map_err(|e| e.to_string())?;

    let cancel_outcome = verify_sibling_stream_cancellation(&client, &target).await?;
    let (healthy_unblocked, is_excess_refused) = verify_slow_peer_and_saturation(&server, &client, &target).await?;

    let stats = server.stop_and_collect_stats().await?;
    assert!(stats.rejected_saturated_connections >= 1);

    let receipt = LiveTestReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "distinct_process_sibling_cancellation_slow_peer_and_saturation",
        initial_state: serde_json::json!({"max_ingress_connections": 2, "delay_ms": 160}),
        planted_fault: "sibling_stream_cancel + slow_peer_stall + excess_connection_saturation",
        observed_outcome: serde_json::json!({
            "cancelled_outcome": format!("{cancel_outcome:?}"),
            "healthy_unblocked": healthy_unblocked,
            "excess_refused": is_excess_refused,
            "rejected_saturated_connections": stats.rejected_saturated_connections,
        }),
        pass_predicate: "sibling_isolated && healthy_unblocked && excess_refused && rejected_saturated_connections >= 1",
        passed: is_excess_refused && stats.rejected_saturated_connections >= 1,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    std::sync::Arc::try_unwrap(client).map_err(|_| "client still shared".to_owned())?.close().await;
    Ok(())
}
