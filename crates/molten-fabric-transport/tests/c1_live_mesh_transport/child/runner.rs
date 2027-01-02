//! Distinct-OS-process child server loop for `c1_live_mesh_transport`.

use super::super::support::*;

fn admit_seeded_client(
    server: &molten_fabric_transport::mesh_shell::IrohPeerMesh,
    idx: usize,
    seed: u8,
) -> TestResult<()> {
    let id = make_secret_key(seed).public();
    server.admit_peer(admit_entry(id, &format!("cli-{idx}"))).map_err(|e| e.to_string())
}

async fn apply_revocation_file(
    server: &molten_fabric_transport::mesh_shell::IrohPeerMesh,
    revoke_seed_file: &std::path::Path,
) -> TestResult<()> {
    let txt = std::fs::read_to_string(revoke_seed_file).map_err(|e| e.to_string())?;
    let seed: u8 = txt.trim().parse().map_err(|e: std::num::ParseIntError| e.to_string())?;
    let _ = server.revoke_peer(make_secret_key(seed).public()).await.map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn run_child_server(cfg_path: &std::path::Path) -> TestResult<()> {
    let raw = std::fs::read(cfg_path).map_err(|e| e.to_string())?;
    let cfg: super::ChildServerConfig = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let pool_cfg = direct_lan_config(DirectLanSpec {
        max_frame_bytes: cfg.max_frame_bytes,
        max_ingress_conns: cfg.max_ingress_connections,
        max_per_peer_ops: cfg.max_per_peer_inflight_ops,
        generation: cfg.initial_generation,
        io_timeout_ms: cfg.io_timeout_ms,
    })?;
    let server = molten_fabric_transport::mesh_shell::IrohPeerMesh::bind(
        loopback_zero(),
        make_capability(cfg.seed, &cfg.tag)?,
        pool_cfg,
        None,
    )
    .await
    .map_err(|e| e.to_string())?;
    for (idx, &seed) in cfg.admitted_client_seeds.iter().enumerate() {
        admit_seeded_client(&server, idx, seed)?;
    }
    let ingress = server.spawn_bounded_ingress(cfg.fault.to_fault_mode());
    let ready = super::ChildReadyInfo {
        pid: std::process::id(),
        endpoint_id: server.local_endpoint_id().to_string(),
        socket_addr: server.local_addr(),
    };
    let tmp_ready = cfg.ready_file.with_extension("tmp");
    std::fs::write(&tmp_ready, serde_json::to_vec(&ready).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp_ready, &cfg.ready_file).map_err(|e| e.to_string())?;

    let mut has_revoked_once = false;
    let run_loop = tokio::time::timeout(std::time::Duration::from_secs(30), async {
        while !cfg.stop_file.exists() {
            if !has_revoked_once && cfg.revoke_seed_file.exists() {
                apply_revocation_file(&server, &cfg.revoke_seed_file).await?;
                has_revoked_once = true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        Ok::<(), String>(())
    })
    .await;
    if let Ok(inner) = run_loop {
        inner?;
    }

    let stats = ingress.stats();
    let received_requests = ingress.received_requests().await.len();
    let summary = super::ChildStatsSummary {
        pid: std::process::id(),
        accepted_connections: stats.accepted_connections,
        rejected_saturated_connections: stats.rejected_saturated_connections,
        rejected_unadmitted_connections: stats.rejected_unadmitted_connections,
        frames_acked: stats.frames_acked,
        heartbeats_received: stats.heartbeats_received,
        streams_rejected: stats.streams_rejected,
        received_requests,
    };
    let tmp_stats = cfg.stats_file.with_extension("tmp");
    std::fs::write(&tmp_stats, serde_json::to_vec(&summary).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp_stats, &cfg.stats_file).map_err(|e| e.to_string())?;
    debug_assert!(cfg.stats_file.exists());
    debug_assert_eq!(summary.pid, std::process::id());
    ingress.shutdown().await;
    server.close().await;
    Ok(())
}
