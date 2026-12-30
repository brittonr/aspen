//! Distinct-process planted negative controls for `molten/mesh-pool/2`:
//! peer-identity mismatch, unauthorized ALPN, oversized frame, truncated stream,
//! compact ACK anomalies, abrupt disconnect + generation-rotated reconnect, and peer revocation.

// r[verify molten.fabric_transport.pooled_multiplexed_mesh]
// r[verify molten.fabric_transport.bounded_concurrent_ingress]

use super::support::*;
use super::worker::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_peer_mismatch_and_unauthorized_alpn_fail_closed() -> TestResult<()> {
    let dir = TempDirGuard::new(&std::env::temp_dir(), "c1-neg-auth")?;
    let cfg = default_child_cfg(dir.path(), 0x21, "auth-srv", vec![0x22], ChildFaultSpec::Normal);
    let server = spawn_child_server(dir.path(), cfg).await?;

    // Planted fault 1: unadmitted peer identity dials molten/mesh-pool/2.
    let rogue_ep = bind_raw_endpoint(0x23).await?;
    let rogue_dial = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        rogue_ep.connect(server.endpoint_addr(), molten_fabric_transport::MESH_POOL_V2_ALPN.as_bytes()),
    )
    .await;
    let is_rogue_closed = match rogue_dial {
        Ok(Ok(conn)) => tokio::time::timeout(std::time::Duration::from_secs(2), conn.closed()).await.is_ok(),
        _ => true,
    };
    assert!(is_rogue_closed, "unadmitted peer identity must be closed fail-closed");

    // Planted fault 2: admitted peer dials unauthorized legacy ALPN.
    let legacy_ep = bind_raw_endpoint(0x22).await?;
    let legacy_dial = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        legacy_ep.connect(server.endpoint_addr(), molten_fabric_transport::LEGACY_ECHO_ALPN.as_bytes()),
    )
    .await;
    let is_legacy_refused = !matches!(legacy_dial, Ok(Ok(_)));
    assert!(is_legacy_refused, "unauthorized legacy ALPN must be refused fail-closed");
    legacy_ep.close().await;
    rogue_ep.close().await;

    // Positive control: admitted peer on authorized ALPN still succeeds cleanly.
    let good_cli = bind_client_mesh(0x22, "good-cli", direct_lan_config(65_536, 4, 32, 1, 3_000)?).await?;
    good_cli.admit_peer(admit_entry(server.endpoint_id, "auth-srv")).map_err(|e| e.to_string())?;
    let ok = good_cli
        .send_request(
            &server.target(),
            molten_fabric_transport::MeshFrameSequence::new(1),
            b"authorized-ok",
            molten_fabric_transport::MeshTickMs::new(10),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(ok.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);

    let stats = server.stop_and_collect_stats().await?;
    assert_eq!(stats.frames_acked, 1);

    let receipt = LiveTestReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "distinct_process_peer_mismatch_and_unauthorized_alpn",
        initial_state: serde_json::json!({"admitted_client_seed": 0x22, "rogue_seed": 0x23}),
        planted_fault: "unadmitted_peer_identity + unauthorized_legacy_alpn",
        observed_outcome: serde_json::json!({
            "rogue_closed": is_rogue_closed,
            "legacy_alpn_refused": is_legacy_refused,
            "authorized_frames_acked": stats.frames_acked,
        }),
        pass_predicate: "rogue_closed && legacy_alpn_refused && authorized_frames_acked == 1",
        passed: is_rogue_closed && is_legacy_refused && stats.frames_acked == 1,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    good_cli.close().await;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_oversized_frame_and_truncated_stream_denied_fail_closed() -> TestResult<()> {
    let dir = TempDirGuard::new(&std::env::temp_dir(), "c1-neg-wire")?;
    let mut cfg = default_child_cfg(dir.path(), 0x25, "wire-srv", vec![0x26, 0x27], ChildFaultSpec::Normal);
    cfg.max_frame_bytes = 1_024;
    let server = spawn_child_server(dir.path(), cfg).await?;

    // Planted fault 1: client-side oversized payload (> 1024 bytes) denied before wire submission.
    let cli = bind_client_mesh(0x26, "wire-cli", direct_lan_config(1_024, 4, 32, 1, 2_000)?).await?;
    cli.admit_peer(admit_entry(server.endpoint_id, "wire-srv")).map_err(|e| e.to_string())?;
    let oversized_err = cli
        .send_request(
            &server.target(),
            molten_fabric_transport::MeshFrameSequence::new(1),
            &vec![0xABu8; 1_025],
            molten_fabric_transport::MeshTickMs::new(1),
        )
        .await;
    let is_client_bound_denied = matches!(
        oversized_err,
        Err(molten_fabric_transport::mesh_shell::FrameError::Pool(
            molten_fabric_transport::MeshPoolIssue::BoundExceeded {
                field: "max-frame-bytes",
                actual: 1_025,
                maximum: 1_024,
            }
        ))
    );
    assert!(
        is_client_bound_denied,
        "expected BoundExceeded(max-frame-bytes, 1025 > 1024), got {oversized_err:?}"
    );

    // Planted fault 2 & 3: raw wire oversized header (4096 > 1024) + truncated header + truncated body.
    let raw_ep = bind_raw_endpoint(0x27).await?;
    let raw_conn = raw_ep
        .connect(server.endpoint_addr(), molten_fabric_transport::MESH_POOL_V2_ALPN.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

    // 2a. Oversized wire header (len = 4096 > server max_frame_bytes = 1024).
    let (mut s_over, mut r_over) = raw_conn.open_bi().await.map_err(|e| e.to_string())?;
    let mut hdr = [0u8; molten_fabric_transport::mesh_shell::REQUEST_HEADER_BYTES];
    hdr[0..8].copy_from_slice(&1u64.to_le_bytes());
    hdr[8..16].copy_from_slice(&1u64.to_le_bytes());
    hdr[16..24].copy_from_slice(&1u64.to_le_bytes());
    hdr[24..28].copy_from_slice(&4_096u32.to_le_bytes());
    s_over.write_all(&hdr).await.map_err(|e| e.to_string())?;
    s_over.finish().map_err(|e| e.to_string())?;
    assert!(r_over.read_to_end(64).await.unwrap_or_default().is_empty());

    // 2b. Truncated header (12 bytes instead of 28) finished early.
    let (mut s_trunc_hdr, mut r_trunc_hdr) = raw_conn.open_bi().await.map_err(|e| e.to_string())?;
    s_trunc_hdr.write_all(&[0x01u8; 12]).await.map_err(|e| e.to_string())?;
    s_trunc_hdr.finish().map_err(|e| e.to_string())?;
    assert!(r_trunc_hdr.read_to_end(64).await.unwrap_or_default().is_empty());

    // 2c. Valid header advertising 512 bytes, truncated body of 64 bytes.
    let (mut s_trunc_body, mut r_trunc_body) = raw_conn.open_bi().await.map_err(|e| e.to_string())?;
    hdr[24..28].copy_from_slice(&512u32.to_le_bytes());
    s_trunc_body.write_all(&hdr).await.map_err(|e| e.to_string())?;
    s_trunc_body.write_all(&[0xCDu8; 64]).await.map_err(|e| e.to_string())?;
    s_trunc_body.finish().map_err(|e| e.to_string())?;
    assert!(r_trunc_body.read_to_end(64).await.unwrap_or_default().is_empty());

    // Healthy bounded request still succeeds cleanly after malformed/truncated streams.
    let healthy = cli
        .send_request(
            &server.target(),
            molten_fabric_transport::MeshFrameSequence::new(2),
            b"bounded-ok",
            molten_fabric_transport::MeshTickMs::new(2),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(healthy.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);

    raw_conn.close(0u32.into(), b"done");
    raw_ep.close().await;
    cli.close().await;
    let stats = server.stop_and_collect_stats().await?;
    assert!(
        stats.streams_rejected >= 3,
        "expected >=3 rejected malformed/oversized streams, got {}",
        stats.streams_rejected
    );
    assert_eq!(stats.frames_acked, 1);

    let receipt = LiveTestReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "distinct_process_oversized_frame_and_truncated_stream_denial",
        initial_state: serde_json::json!({"max_frame_bytes": 1_024}),
        planted_fault: "client_oversized_1025 + wire_oversized_4096 + truncated_header + truncated_body",
        observed_outcome: serde_json::json!({
            "client_bound_denied": is_client_bound_denied,
            "server_streams_rejected": stats.streams_rejected,
            "healthy_frames_acked": stats.frames_acked,
        }),
        pass_predicate: "client_bound_denied && server_streams_rejected >= 3 && healthy_frames_acked == 1",
        passed: is_client_bound_denied && stats.streams_rejected >= 3 && stats.frames_acked == 1,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_ack_anomalies_disconnect_reconnect_and_revocation() -> TestResult<()> {
    let dir = TempDirGuard::new(&std::env::temp_dir(), "c1-neg-ack-reconn")?;
    let anomaly_cases = [
        (
            0x31u8,
            0x32u8,
            "withhold",
            ChildFaultSpec::WithholdAck,
            molten_fabric_transport::AckAnomaly::AbsentAck,
        ),
        (
            0x33u8,
            0x34u8,
            "wrong-stream",
            ChildFaultSpec::WrongStreamIdAck,
            molten_fabric_transport::AckAnomaly::WrongStreamId,
        ),
        (
            0x35u8,
            0x36u8,
            "corrupt-digest",
            ChildFaultSpec::CorruptDigestAck,
            molten_fabric_transport::AckAnomaly::DigestMismatch,
        ),
    ];
    for (srv_seed, cli_seed, tag, fault, expected) in anomaly_cases {
        let mut cfg = default_child_cfg(dir.path(), srv_seed, tag, vec![cli_seed], fault);
        cfg.io_timeout_ms = 250;
        let srv = spawn_child_server(dir.path(), cfg).await?;
        let cli = bind_client_mesh(cli_seed, tag, direct_lan_config(65_536, 4, 8, 1, 250)?).await?;
        cli.admit_peer(admit_entry(srv.endpoint_id, tag)).map_err(|e| e.to_string())?;
        let rcpt = cli
            .send_request(
                &srv.target(),
                molten_fabric_transport::MeshFrameSequence::new(1),
                b"planted-ack-fault",
                molten_fabric_transport::MeshTickMs::new(10),
            )
            .await
            .map_err(|e| e.to_string())?;
        assert_eq!(rcpt.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Uncertain);
        assert_eq!(rcpt.verdict.retry, molten_fabric_transport::RetryDisposition::UnsafeWithoutReconciliation);
        assert_eq!(rcpt.verdict.boundary, None);
        assert_eq!(rcpt.verdict.anomaly, Some(expected));
        cli.close().await;
        let _ = srv.stop_and_collect_stats().await?;
    }

    // Disconnect (SIGKILL) -> fail-closed -> generation-2 reconnect -> live revocation fail-closed.
    let cfg_g1 = default_child_cfg(dir.path(), 0x39, "reconn-g1", vec![0x3A], ChildFaultSpec::Normal);
    let srv_g1 = spawn_child_server(dir.path(), cfg_g1).await?;
    let cli = bind_client_mesh(0x3A, "reconn-cli", direct_lan_config(65_536, 4, 8, 1, 600)?).await?;
    cli.admit_peer(admit_entry(srv_g1.endpoint_id, "reconn")).map_err(|e| e.to_string())?;
    let g1_target = srv_g1.target();
    let r1 = cli
        .send_request(
            &g1_target,
            molten_fabric_transport::MeshFrameSequence::new(1),
            b"before-crash",
            molten_fabric_transport::MeshTickMs::new(1),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(r1.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);

    srv_g1.kill_abruptly()?;
    let after_kill = cli
        .send_request(
            &g1_target,
            molten_fabric_transport::MeshFrameSequence::new(2),
            b"to-dead-proc",
            molten_fabric_transport::MeshTickMs::new(2),
        )
        .await;
    let is_dead_failed_closed = match &after_kill {
        Err(_) => true,
        Ok(r) => r.verdict.outcome != molten_fabric_transport::DeliveryOutcome::Delivered,
    };
    assert!(is_dead_failed_closed, "request to killed peer must never report Delivered");

    let mut cfg_g2 = default_child_cfg(dir.path(), 0x39, "reconn-g2", vec![0x3A], ChildFaultSpec::Normal);
    cfg_g2.initial_generation = 2;
    let srv_g2 = spawn_child_server(dir.path(), cfg_g2).await?;
    let gen2 = molten_fabric_transport::MeshGeneration::new(2).map_err(|e| e.code().to_owned())?;
    let _ = cli.rotate_generation(gen2).await.map_err(|e| e.to_string())?;
    let r2 = cli
        .send_request(
            &srv_g2.target(),
            molten_fabric_transport::MeshFrameSequence::new(3),
            b"after-gen2-reconnect",
            molten_fabric_transport::MeshTickMs::new(3),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(r2.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);
    assert_eq!(r2.generation.get(), 2);

    // Revoke client live on server child -> next stream/send fails closed.
    srv_g2.trigger_peer_revocation(0x3A).await?;
    let after_revoke = cli
        .send_request(
            &srv_g2.target(),
            molten_fabric_transport::MeshFrameSequence::new(4),
            b"after-revoke",
            molten_fabric_transport::MeshTickMs::new(4),
        )
        .await;
    let is_revoked_denied = match &after_revoke {
        Err(_) => true,
        Ok(r) => r.verdict.outcome != molten_fabric_transport::DeliveryOutcome::Delivered,
    };
    assert!(is_revoked_denied, "revoked peer must never earn Delivered after server revocation");

    cli.close().await;
    let stats_g2 = srv_g2.stop_and_collect_stats().await?;
    assert_eq!(stats_g2.frames_acked, 1);

    let receipt = LiveTestReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "distinct_process_ack_anomalies_disconnect_reconnect_and_revocation",
        initial_state: serde_json::json!({"initial_generation": 1, "rotated_generation": 2}),
        planted_fault: "withhold_ack + wrong_stream_ack + corrupt_digest_ack + sigkill_disconnect + live_revocation",
        observed_outcome: serde_json::json!({
            "dead_peer_failed_closed": is_dead_failed_closed,
            "gen2_reconnect_delivered": r2.verdict.outcome == molten_fabric_transport::DeliveryOutcome::Delivered,
            "revoked_peer_denied": is_revoked_denied,
            "gen2_frames_acked": stats_g2.frames_acked,
        }),
        pass_predicate: "all_ack_anomalies_uncertain && dead_peer_failed_closed && gen2_reconnect_delivered && revoked_peer_denied",
        passed: is_dead_failed_closed && is_revoked_denied && stats_g2.frames_acked == 1,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    Ok(())
}
