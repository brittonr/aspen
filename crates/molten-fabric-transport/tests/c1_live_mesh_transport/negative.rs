//! Distinct-process planted negative controls for `molten/mesh-pool/2`:
//! peer-identity mismatch, unauthorized ALPN, oversized frame, truncated stream,
//! compact ACK anomalies, abrupt disconnect + generation-rotated reconnect, and peer revocation.

// r[verify molten.fabric_transport.pooled_multiplexed_mesh]
// r[verify molten.fabric_transport.bounded_concurrent_ingress]

mod faults;

use super::support::*;
use super::worker::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_peer_mismatch_and_unauthorized_alpn_fail_closed() -> TestResult<()> {
    let dir = TempDirGuard::new(&std::env::temp_dir(), "c1-neg-auth")?;
    let cfg = default_child_cfg(dir.path(), 0x21, "auth-srv", vec![0x22], ChildFaultSpec::Normal);
    let server = spawn_child_server(dir.path(), cfg).await?;

    let rogue_ep = bind_raw_endpoint(0x23).await?;
    let rogue_dial = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        rogue_ep.connect(server.endpoint_addr(), molten_fabric_transport::MESH_POOL_V2_ALPN.as_bytes()),
    )
    .await;
    let is_rogue_closed = if let Ok(Ok(conn)) = rogue_dial {
        tokio::time::timeout(std::time::Duration::from_secs(2), conn.closed()).await.is_ok()
    } else {
        true
    };
    assert!(is_rogue_closed, "unadmitted peer identity must be closed fail-closed");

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

    let good_cli = bind_client_mesh(
        0x22,
        "good-cli",
        direct_lan_config(DirectLanSpec {
            max_frame_bytes: 65_536,
            max_ingress_conns: 4,
            max_per_peer_ops: 32,
            generation: 1,
            io_timeout_ms: 3_000,
        })?,
    )
    .await?;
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

async fn send_malformed_wire_streams(server: &SpawnedChildServer) -> TestResult<()> {
    let raw_ep = bind_raw_endpoint(0x27).await?;
    let raw_conn = raw_ep
        .connect(server.endpoint_addr(), molten_fabric_transport::MESH_POOL_V2_ALPN.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

    let (mut s_over, mut r_over) = raw_conn.open_bi().await.map_err(|e| e.to_string())?;
    let mut hdr = [0u8; molten_fabric_transport::mesh_shell::REQUEST_HEADER_BYTES];
    hdr[0..8].copy_from_slice(&1u64.to_le_bytes());
    hdr[8..16].copy_from_slice(&1u64.to_le_bytes());
    hdr[16..24].copy_from_slice(&1u64.to_le_bytes());
    hdr[24..28].copy_from_slice(&4_096u32.to_le_bytes());
    s_over.write_all(&hdr).await.map_err(|e| e.to_string())?;
    s_over.finish().map_err(|e| e.to_string())?;
    assert!(r_over.read_to_end(64).await.unwrap_or_default().is_empty());

    let (mut s_trunc_hdr, mut r_trunc_hdr) = raw_conn.open_bi().await.map_err(|e| e.to_string())?;
    s_trunc_hdr.write_all(&[0x01u8; 12]).await.map_err(|e| e.to_string())?;
    s_trunc_hdr.finish().map_err(|e| e.to_string())?;
    assert!(r_trunc_hdr.read_to_end(64).await.unwrap_or_default().is_empty());

    let (mut s_trunc_body, mut r_trunc_body) = raw_conn.open_bi().await.map_err(|e| e.to_string())?;
    hdr[24..28].copy_from_slice(&512u32.to_le_bytes());
    s_trunc_body.write_all(&hdr).await.map_err(|e| e.to_string())?;
    s_trunc_body.write_all(&[0xCDu8; 64]).await.map_err(|e| e.to_string())?;
    s_trunc_body.finish().map_err(|e| e.to_string())?;
    assert!(r_trunc_body.read_to_end(64).await.unwrap_or_default().is_empty());

    raw_conn.close(0u32.into(), b"done");
    raw_ep.close().await;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_oversized_frame_and_truncated_stream_denied_fail_closed() -> TestResult<()> {
    let dir = TempDirGuard::new(&std::env::temp_dir(), "c1-neg-wire")?;
    let mut cfg = default_child_cfg(dir.path(), 0x25, "wire-srv", vec![0x26, 0x27], ChildFaultSpec::Normal);
    cfg.max_frame_bytes = 1_024;
    let server = spawn_child_server(dir.path(), cfg).await?;

    let cli = bind_client_mesh(
        0x26,
        "wire-cli",
        direct_lan_config(DirectLanSpec {
            max_frame_bytes: 1_024,
            max_ingress_conns: 4,
            max_per_peer_ops: 32,
            generation: 1,
            io_timeout_ms: 2_000,
        })?,
    )
    .await?;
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

    send_malformed_wire_streams(&server).await?;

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
