//! Distinct-OS-process `IrohPeerMesh` server launcher and RAII child lifecycle guard.

use super::support::*;

pub const CHILD_CONFIG_ENV: &str = "MOLTEN_C1_LIVE_MESH_CHILD_CONFIG";

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[octet::sealed_enum]
pub enum ChildFaultSpec {
    Normal,
    WithholdAck,
    WrongStreamIdAck,
    CorruptDigestAck,
    DelayBeforeAckMs(u64),
}

impl ChildFaultSpec {
    fn to_fault_mode(self) -> molten_fabric_transport::mesh_shell::FaultMode {
        match self {
            Self::Normal => molten_fabric_transport::mesh_shell::FaultMode::Normal,
            Self::WithholdAck => molten_fabric_transport::mesh_shell::FaultMode::WithholdAck,
            Self::WrongStreamIdAck => molten_fabric_transport::mesh_shell::FaultMode::WrongStreamIdAck,
            Self::CorruptDigestAck => molten_fabric_transport::mesh_shell::FaultMode::CorruptDigestAck,
            Self::DelayBeforeAckMs(ms) => molten_fabric_transport::mesh_shell::FaultMode::DelayBeforeAckMs(ms),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChildServerConfig {
    pub seed: u8,
    pub tag: String,
    pub max_frame_bytes: u64,
    pub max_ingress_connections: u32,
    pub max_per_peer_inflight_ops: u32,
    pub initial_generation: u64,
    pub io_timeout_ms: u64,
    pub fault: ChildFaultSpec,
    pub admitted_client_seeds: Vec<u8>,
    pub ready_file: std::path::PathBuf,
    pub stop_file: std::path::PathBuf,
    pub revoke_seed_file: std::path::PathBuf,
    pub stats_file: std::path::PathBuf,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChildReadyInfo {
    pub pid: u32,
    pub endpoint_id: String,
    pub socket_addr: std::net::SocketAddr,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChildStatsSummary {
    pub pid: u32,
    pub accepted_connections: u64,
    pub rejected_saturated_connections: u64,
    pub rejected_unadmitted_connections: u64,
    pub frames_acked: u64,
    pub heartbeats_received: u64,
    pub streams_rejected: u64,
    pub received_requests: usize,
}

pub struct SpawnedChildServer {
    child: std::process::Child,
    pub ready: ChildReadyInfo,
    pub endpoint_id: iroh::EndpointId,
    stop_file: std::path::PathBuf,
    revoke_seed_file: std::path::PathBuf,
    stats_file: std::path::PathBuf,
    finished: bool,
}

impl SpawnedChildServer {
    pub fn target(&self) -> molten_fabric_transport::mesh_shell::PeerTargetAddr {
        molten_fabric_transport::mesh_shell::PeerTargetAddr::Explicit(self.endpoint_addr())
    }
    pub fn endpoint_addr(&self) -> iroh::EndpointAddr {
        iroh::EndpointAddr::from_parts(self.endpoint_id, [iroh::TransportAddr::Ip(self.ready.socket_addr)])
    }

    pub async fn trigger_peer_revocation(&self, seed: u8) -> TestResult<()> {
        let tmp = self.revoke_seed_file.with_extension("tmp");
        std::fs::write(&tmp, seed.to_string()).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &self.revoke_seed_file).map_err(|e| e.to_string())?;
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        Ok(())
    }

    pub async fn stop_and_collect_stats(mut self) -> TestResult<ChildStatsSummary> {
        std::fs::write(&self.stop_file, b"stop").map_err(|e| e.to_string())?;
        let wait_result = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                if let Some(status) = self.child.try_wait().map_err(|e| e.to_string())? {
                    self.finished = true;
                    if !status.success() {
                        return Err(format!("child server exited with non-zero status: {status}"));
                    }
                    return Ok(());
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await;
        match wait_result {
            Ok(inner) => inner?,
            Err(_elapsed) => {
                self.finished = true;
                return match terminate_child(&mut self.child) {
                    Ok(()) => Err("timed out waiting for child server clean shutdown".to_owned()),
                    Err(cleanup_err) => {
                        Err(format!("timed out waiting for child server clean shutdown ({cleanup_err})"))
                    }
                };
            }
        }
        let bytes = std::fs::read(&self.stats_file).map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }

    pub fn kill_abruptly(mut self) -> TestResult<()> {
        terminate_child(&mut self.child)?;
        self.finished = true;
        Ok(())
    }
}

fn terminate_child(child: &mut std::process::Child) -> TestResult<()> {
    if child.try_wait().map_err(|e| format!("poll child server: {e}"))?.is_none() {
        if let Err(err) = child.kill()
            && err.kind() != std::io::ErrorKind::InvalidInput
        {
            return Err(format!("kill child server: {err}"));
        }
        child.wait().map_err(|e| format!("reap child server: {e}"))?;
    }
    Ok(())
}

impl Drop for SpawnedChildServer {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

pub async fn spawn_child_server(dir: &std::path::Path, cfg: ChildServerConfig) -> TestResult<SpawnedChildServer> {
    let cfg_path = dir.join(format!("child-cfg-{}.json", cfg.tag));
    let ready_file = cfg.ready_file.clone();
    let stop_file = cfg.stop_file.clone();
    let revoke_seed_file = cfg.revoke_seed_file.clone();
    let stats_file = cfg.stats_file.clone();
    std::fs::write(&cfg_path, serde_json::to_vec(&cfg).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = std::process::Command::new(exe)
        .args(["--exact", "c1_distinct_process_server_role", "--nocapture"])
        .env(CHILD_CONFIG_ENV, &cfg_path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::inherit())
        .spawn()
        .map_err(|e| e.to_string())?;

    let ready_result = tokio::time::timeout(std::time::Duration::from_secs(12), async {
        loop {
            if ready_file.exists() {
                let raw = std::fs::read(&ready_file).map_err(|e| e.to_string())?;
                return serde_json::from_slice::<ChildReadyInfo>(&raw).map_err(|e| e.to_string());
            }
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                return Err(format!("child server exited before ready: {status}"));
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
    let ready: ChildReadyInfo = match ready_result {
        Ok(inner) => inner?,
        Err(_elapsed) => {
            return match terminate_child(&mut child) {
                Ok(()) => Err("timed out waiting for child server ready file".to_owned()),
                Err(cleanup_err) => Err(format!("timed out waiting for child server ready file ({cleanup_err})")),
            };
        }
    };
    let endpoint_id: iroh::EndpointId = ready.endpoint_id.parse().map_err(|e: iroh::KeyParsingError| e.to_string())?;
    if ready.pid == std::process::id() {
        return match terminate_child(&mut child) {
            Ok(()) => Err("child server PID matched parent process PID".to_owned()),
            Err(cleanup_err) => Err(format!("child server PID matched parent process PID ({cleanup_err})")),
        };
    }
    Ok(SpawnedChildServer {
        child,
        ready,
        endpoint_id,
        stop_file,
        revoke_seed_file,
        stats_file,
        finished: false,
    })
}

pub async fn run_child_server(cfg_path: &std::path::Path) -> TestResult<()> {
    let raw = std::fs::read(cfg_path).map_err(|e| e.to_string())?;
    let cfg: ChildServerConfig = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let pool_cfg = direct_lan_config(
        cfg.max_frame_bytes,
        cfg.max_ingress_connections,
        cfg.max_per_peer_inflight_ops,
        cfg.initial_generation,
        cfg.io_timeout_ms,
    )?;
    let server = molten_fabric_transport::mesh_shell::IrohPeerMesh::bind(
        loopback_zero(),
        make_capability(cfg.seed, &cfg.tag)?,
        pool_cfg,
        None,
    )
    .await
    .map_err(|e| e.to_string())?;
    for (idx, seed) in cfg.admitted_client_seeds.iter().enumerate() {
        let id = make_secret_key(*seed).public();
        server.admit_peer(admit_entry(id, &format!("cli-{idx}"))).map_err(|e| e.to_string())?;
    }
    let ingress = server.spawn_bounded_ingress(cfg.fault.to_fault_mode());
    let ready = ChildReadyInfo {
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
                let txt = std::fs::read_to_string(&cfg.revoke_seed_file).map_err(|e| e.to_string())?;
                let seed: u8 = txt.trim().parse().map_err(|e: std::num::ParseIntError| e.to_string())?;
                let target_id = make_secret_key(seed).public();
                let _ = server.revoke_peer(target_id).await.map_err(|e| e.to_string())?;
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
    let summary = ChildStatsSummary {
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
    ingress.shutdown().await;
    server.close().await;
    Ok(())
}

pub fn default_child_cfg(
    dir: &std::path::Path,
    seed: u8,
    tag: &str,
    admitted_client_seeds: Vec<u8>,
    fault: ChildFaultSpec,
) -> ChildServerConfig {
    ChildServerConfig {
        seed,
        tag: tag.to_owned(),
        max_frame_bytes: 65_536,
        max_ingress_connections: 4,
        max_per_peer_inflight_ops: 32,
        initial_generation: 1,
        io_timeout_ms: 3_000,
        fault,
        admitted_client_seeds,
        ready_file: dir.join(format!("{tag}-ready.json")),
        stop_file: dir.join(format!("{tag}-stop")),
        revoke_seed_file: dir.join(format!("{tag}-revoke")),
        stats_file: dir.join(format!("{tag}-stats.json")),
    }
}
