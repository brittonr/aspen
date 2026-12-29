//! Distinct-OS-process live Raft node launcher for multi-process cluster testing.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use molten_raft_runtime::BootstrapMode;
use molten_raft_runtime::ClusterKey;
use molten_raft_runtime::MeshRelayPolicy;
use molten_raft_runtime::RaftNodeConfig;
use molten_raft_runtime::ReplicatedCoordinationBackend;

use super::support::TestResult;

pub const CHILD_CONFIG_ENV: &str = "MOLTEN_C3_LIVE_RAFT_CHILD_CONFIG";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChildRaftConfig {
    pub group_name: String,
    pub node_id: String,
    pub listen_addr: SocketAddr,
    pub peers: BTreeMap<String, SocketAddr>,
    pub secret_seed: u8,
    pub state_dir: PathBuf,
    pub preferred_leader: Option<String>,
    pub ready_file: PathBuf,
    pub stop_file: PathBuf,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChildRaftReady {
    pub pid: u32,
    pub node_id: String,
}

pub struct SpawnedRaftChild {
    child: std::process::Child,
    pub ready: ChildRaftReady,
    finished: bool,
}

fn terminate_child(child: &mut std::process::Child) -> TestResult<()> {
    if let Err(err) = child.kill()
        && err.kind() != std::io::ErrorKind::InvalidInput
    {
        return Err(format!("failed to kill raft child: {err}"));
    }
    child.wait().map(|_| ()).map_err(|err| format!("failed to wait for raft child: {err}"))
}

impl SpawnedRaftChild {
    pub fn kill_abruptly(mut self) -> TestResult<()> {
        terminate_child(&mut self.child)?;
        self.finished = true;
        Ok(())
    }
}

impl Drop for SpawnedRaftChild {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

pub async fn spawn_raft_child(dir: &Path, cfg: ChildRaftConfig) -> TestResult<SpawnedRaftChild> {
    let cfg_path = dir.join(format!("raft-child-{}.json", cfg.node_id));
    let ready_file = cfg.ready_file.clone();
    std::fs::write(&cfg_path, serde_json::to_vec(&cfg).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = std::process::Command::new(exe)
        .args(["--exact", "c3_distinct_process_raft_node_role", "--nocapture"])
        .env(CHILD_CONFIG_ENV, &cfg_path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::inherit())
        .spawn()
        .map_err(|e| e.to_string())?;

    const READY_TIMEOUT_SECS: u64 = 12;
    const READY_POLL_MS: u64 = 20;
    const MAX_READY_POLLS: usize = 664;
    let ready_result = tokio::time::timeout(Duration::from_secs(READY_TIMEOUT_SECS), async {
        for _ in 0..MAX_READY_POLLS {
            if ready_file.exists() {
                let raw = std::fs::read(&ready_file).map_err(|e| e.to_string())?;
                return serde_json::from_slice::<ChildRaftReady>(&raw).map(Some).map_err(|e| e.to_string());
            }
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                return Err(format!("raft child exited before ready: {status}"));
            }
            tokio::time::sleep(Duration::from_millis(READY_POLL_MS)).await;
        }
        Ok(None)
    })
    .await;
    let ready: ChildRaftReady = match ready_result {
        Ok(Ok(Some(ready))) => ready,
        Ok(Err(err)) => return Err(err),
        Ok(Ok(None)) | Err(_) => {
            terminate_child(&mut child)?;
            return Err("timed out waiting for raft child ready file".to_owned());
        }
    };
    if ready.pid == std::process::id() {
        terminate_child(&mut child)?;
        return Err("raft child PID matched parent PID".to_owned());
    }
    Ok(SpawnedRaftChild {
        child,
        ready,
        finished: false,
    })
}

pub async fn run_child_raft_node(cfg_path: &Path) -> TestResult<()> {
    let raw = std::fs::read(cfg_path).map_err(|e| e.to_string())?;
    let cfg: ChildRaftConfig = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let key = ClusterKey::from_secret(&[cfg.secret_seed; 32]).map_err(|e| e.to_string())?;
    let node_cfg = RaftNodeConfig {
        group_name: cfg.group_name,
        command_schema: "aspen.coordination.v1".to_owned(),
        node_id: cfg.node_id.clone(),
        listen_addr: cfg.listen_addr,
        peers: cfg.peers,
        key,
        state_dir: Some(cfg.state_dir),
        tick: Duration::from_millis(30),
        commit_timeout: Duration::from_secs(4),
        snapshot_threshold: 64,
        preferred_leader: cfg.preferred_leader,
        bootstrap_mode: BootstrapMode::Immediate,
        rebuild_on_empty: false,
        relay_policy: MeshRelayPolicy::Disabled,
    };
    let backend = ReplicatedCoordinationBackend::start(node_cfg).await.map_err(|e| e.to_string())?;
    let ready = ChildRaftReady {
        pid: std::process::id(),
        node_id: cfg.node_id,
    };
    let tmp_ready = cfg.ready_file.with_extension("tmp");
    std::fs::write(&tmp_ready, serde_json::to_vec(&ready).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp_ready, &cfg.ready_file).map_err(|e| e.to_string())?;

    let is_timed_out = tokio::time::timeout(Duration::from_secs(35), async {
        while !cfg.stop_file.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .is_err();
    backend.shutdown().await;
    if is_timed_out {
        return Err("child raft node timed out waiting for stop file".to_owned());
    }
    Ok(())
}
