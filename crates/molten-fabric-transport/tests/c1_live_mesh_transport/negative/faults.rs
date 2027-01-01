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
    Ok(())
}

async fn verify_kill_reconnect_and_revocation(dir: &std::path::Path) -> TestResult<(bool, bool, bool, u64)> {
    let cfg_g1 = default_child_cfg(dir, 0x39, "reconn-g1", vec![0x3A], ChildFaultSpec::Normal);
    let srv_g1 = spawn_child_server(dir, cfg_g1).await?;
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

    let mut cfg_g2 = default_child_cfg(dir, 0x39, "reconn-g2", vec![0x3A], ChildFaultSpec::Normal);
    cfg_g2.initial_generation = 2;
    let srv_g2 = spawn_child_server(dir, cfg_g2).await?;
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
