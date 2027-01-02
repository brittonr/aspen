//! Distinct-OS-process `IrohPeerMesh` server launcher and RAII child lifecycle guard.

#[path = "child/runner.rs"]
mod runner;

pub use runner::run_child_server;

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
                if let Some(status) = self.child.try_wait()? {
                    return Ok::<std::process::ExitStatus, std::io::Error>(status);
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await;
        self.finished = true;
        match wait_result {
            Ok(Ok(status)) if status.success() => {}
            Ok(Ok(status)) => return Err(format!("child server exited with non-zero status: {status}")),
            Ok(Err(err)) => return Err(err.to_string()),
            Err(_elapsed) => {
                return Err(fail_with_terminate(&mut self.child, "timed out waiting for child server clean shutdown"));
            }
        }
        let bytes = std::fs::read(&self.stats_file).map_err(|e| e.to_string())?;
        debug_assert!(self.finished);
        debug_assert!(!bytes.is_empty());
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

fn fail_with_terminate(child: &mut std::process::Child, msg: &str) -> String {
    match terminate_child(child) {
        Ok(()) => msg.to_owned(),
        Err(cleanup_err) => format!("{msg} ({cleanup_err})"),
    }
}

fn poll_child_ready(
    ready_file: &std::path::Path,
    child: &mut std::process::Child,
) -> TestResult<Option<ChildReadyInfo>> {
    if ready_file.exists() {
        let raw = std::fs::read(ready_file).map_err(|e| e.to_string())?;
        return serde_json::from_slice::<ChildReadyInfo>(&raw).map(Some).map_err(|e| e.to_string());
    }
    if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
        return Err(format!("child server exited before ready: {status}"));
    }
    Ok(None)
}

pub async fn spawn_child_server(dir: &std::path::Path, cfg: ChildServerConfig) -> TestResult<SpawnedChildServer> {
    let cfg_path = dir.join(format!("child-cfg-{}.json", cfg.tag));
    let (ready_file, stop_file, revoke_seed_file, stats_file) =
        (cfg.ready_file.clone(), cfg.stop_file.clone(), cfg.revoke_seed_file.clone(), cfg.stats_file.clone());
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
            if let Some(ready) = poll_child_ready(&ready_file, &mut child)? {
                return Ok::<ChildReadyInfo, String>(ready);
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
    let ready: ChildReadyInfo = match ready_result {
        Ok(inner) => inner?,
        Err(_elapsed) => return Err(fail_with_terminate(&mut child, "timed out waiting for child server ready file")),
    };
    let endpoint_id: iroh::EndpointId = ready.endpoint_id.parse().map_err(|e: iroh::KeyParsingError| e.to_string())?;
    if ready.pid == std::process::id() {
        return Err(fail_with_terminate(&mut child, "child server PID matched parent process PID"));
    }
    debug_assert_ne!(ready.pid, std::process::id());
    debug_assert!(!ready.endpoint_id.is_empty());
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
