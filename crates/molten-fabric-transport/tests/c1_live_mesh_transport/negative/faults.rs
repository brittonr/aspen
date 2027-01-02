//! Distinct-process ACK anomaly, disconnect/reconnect, and live revocation negative controls.

use super::super::support::*;
use super::super::worker::*;

async fn verify_single_ack_anomaly(
    dir: &std::path::Path,
    case: (u8, u8, &str, ChildFaultSpec, molten_fabric_transport::AckAnomaly),
) -> TestResult<()> {
    let (srv_seed, cli_seed, tag, fault, expected) = case;
    let mut cfg = default_child_cfg(dir, srv_seed, tag, vec![cli_seed], fault);
    cfg.io_timeout_ms = 250;
    let srv = spawn_child_server(dir, cfg).await?;
    let cli = bind_client_mesh(
        cli_seed,
        tag,
        direct_lan_config(DirectLanSpec {
            max_per_peer_ops: 8,
            io_timeout_ms: 250,
            ..DirectLanSpec::STANDARD
        })?,
    )
    .await?;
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
    Ok(())
}

async fn verify_ack_anomaly_cases(dir: &std::path::Path) -> TestResult<()> {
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
    for case in anomaly_cases {
        verify_single_ack_anomaly(dir, case).await?;
    }
    debug_assert_eq!(anomaly_cases.len(), 3);
    debug_assert!(dir.exists());
    Ok(())
}

async fn send_mesh_frame(
    cli: &molten_fabric_transport::mesh_shell::IrohPeerMesh,
    target: &molten_fabric_transport::mesh_shell::PeerTargetAddr,
    seq: u64,
    payload: &[u8],
) -> Result<molten_fabric_transport::mesh_shell::SendReceipt, molten_fabric_transport::mesh_shell::FrameError> {
    cli.send_request(
        target,
        molten_fabric_transport::MeshFrameSequence::new(seq),
        payload,
        molten_fabric_transport::MeshTickMs::new(seq),
    )
    .await
}

fn is_delivered(
    res: &Result<molten_fabric_transport::mesh_shell::SendReceipt, molten_fabric_transport::mesh_shell::FrameError>,
) -> bool {
    matches!(res, Ok(r) if r.verdict.outcome == molten_fabric_transport::DeliveryOutcome::Delivered)
}

async fn verify_kill_reconnect_and_revocation(dir: &std::path::Path) -> TestResult<(bool, bool, bool, u64)> {
    let cfg_g1 = default_child_cfg(dir, 0x39, "reconn-g1", vec![0x3A], ChildFaultSpec::Normal);
    let srv_g1 = spawn_child_server(dir, cfg_g1).await?;
    let cli_cfg = direct_lan_config(DirectLanSpec {
        max_per_peer_ops: 8,
        io_timeout_ms: 600,
        ..DirectLanSpec::STANDARD
    })?;
    let cli = bind_client_mesh(0x3A, "reconn-cli", cli_cfg).await?;
    cli.admit_peer(admit_entry(srv_g1.endpoint_id, "reconn")).map_err(|e| e.to_string())?;
    let g1_target = srv_g1.target();
    let r1 = send_mesh_frame(&cli, &g1_target, 1, b"before-crash").await.map_err(|e| e.to_string())?;
    assert_eq!(r1.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);

    srv_g1.kill_abruptly()?;
    let after_kill = send_mesh_frame(&cli, &g1_target, 2, b"to-dead-proc").await;
    let is_dead_failed_closed = !is_delivered(&after_kill);
    assert!(is_dead_failed_closed, "request to killed peer must never report Delivered");

    let mut cfg_g2 = default_child_cfg(dir, 0x39, "reconn-g2", vec![0x3A], ChildFaultSpec::Normal);
    cfg_g2.initial_generation = 2;
    let srv_g2 = spawn_child_server(dir, cfg_g2).await?;
    let gen2 = molten_fabric_transport::MeshGeneration::new(2).map_err(|e| e.code().to_owned())?;
    let _ = cli.rotate_generation(gen2).await.map_err(|e| e.to_string())?;
    let g2_target = srv_g2.target();
    let r2 = send_mesh_frame(&cli, &g2_target, 3, b"after-gen2-reconnect").await.map_err(|e| e.to_string())?;
    assert_eq!(r2.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);
    assert_eq!(r2.generation.get(), 2);

    srv_g2.trigger_peer_revocation(0x3A).await?;
    let after_revoke = send_mesh_frame(&cli, &g2_target, 4, b"after-revoke").await;
    let is_revoked_denied = !is_delivered(&after_revoke);
    assert!(is_revoked_denied, "revoked peer must never earn Delivered after server revocation");

    cli.close().await;
    let stats_g2 = srv_g2.stop_and_collect_stats().await?;
    assert_eq!(stats_g2.frames_acked, 1);
    Ok((
        is_dead_failed_closed,
        r2.verdict.outcome == molten_fabric_transport::DeliveryOutcome::Delivered,
        is_revoked_denied,
        stats_g2.frames_acked,
    ))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_ack_anomalies_disconnect_reconnect_and_revocation() -> TestResult<()> {
    let dir = TempDirGuard::new(&std::env::temp_dir(), "c1-neg-ack-reconn")?;
    verify_ack_anomaly_cases(dir.path()).await?;
    let (is_dead_failed_closed, gen2_delivered, is_revoked_denied, frames_acked) =
        verify_kill_reconnect_and_revocation(dir.path()).await?;

    let receipt = LiveTestReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "distinct_process_ack_anomalies_disconnect_reconnect_and_revocation",
        initial_state: serde_json::json!({"initial_generation": 1, "rotated_generation": 2}),
        planted_fault: "withhold_ack + wrong_stream_ack + corrupt_digest_ack + sigkill_disconnect + live_revocation",
        observed_outcome: serde_json::json!({
            "dead_peer_failed_closed": is_dead_failed_closed,
            "gen2_reconnect_delivered": gen2_delivered,
            "revoked_peer_denied": is_revoked_denied,
            "gen2_frames_acked": frames_acked,
        }),
        pass_predicate: "all_ack_anomalies_uncertain && dead_peer_failed_closed && gen2_reconnect_delivered && revoked_peer_denied",
        passed: is_dead_failed_closed && is_revoked_denied && frames_acked == 1,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    Ok(())
}
