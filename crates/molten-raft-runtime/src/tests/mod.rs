//! Live multi-node Iroh QUIC + Redb integration tests for `molten-raft-runtime`.

mod origin;
mod quorum;

use crate::RaftStateMachine;

#[derive(Default)]
pub(super) struct KvStateMachine {
    pub(super) entries: std::sync::Mutex<std::collections::BTreeMap<String, String>>,
}

impl KvStateMachine {
    pub(super) fn get(&self, key: &str) -> Option<String> {
        self.entries.lock().ok().and_then(|map| map.get(key).cloned())
    }
}

impl RaftStateMachine for KvStateMachine {
    fn apply(&self, _log_index: u64, _term: u64, _fencing_token: u64, payload: &[u8]) -> Result<Vec<u8>, String> {
        let pair: (String, String) =
            serde_json::from_slice(payload).map_err(|err| format!("decode kv command: {err}"))?;
        let mut map = self.entries.lock().map_err(|_| "kv lock poisoned".to_owned())?;
        map.insert(pair.0, pair.1.clone());
        Ok(pair.1.into_bytes())
    }

    fn create_snapshot(&self) -> Result<Vec<u8>, String> {
        let map = self.entries.lock().map_err(|_| "kv lock poisoned".to_owned())?;
        serde_json::to_vec(&*map).map_err(|err| format!("encode kv snapshot: {err}"))
    }

    fn install_snapshot(
        &self,
        _last_included_index: u64,
        _last_included_term: u64,
        bytes: &[u8],
    ) -> Result<(), String> {
        let restored: std::collections::BTreeMap<String, String> =
            serde_json::from_slice(bytes).map_err(|err| format!("decode kv snapshot: {err}"))?;
        let mut map = self.entries.lock().map_err(|_| "kv lock poisoned".to_owned())?;
        *map = restored;
        Ok(())
    }
}

pub(super) fn free_udp_addr() -> Result<std::net::SocketAddr, String> {
    let sock =
        std::net::UdpSocket::bind(std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0))
            .map_err(|err| err.to_string())?;
    sock.local_addr().map_err(|err| err.to_string())
}

pub(super) struct NodeSetup<'a> {
    pub(super) group_name: &'a str,
    pub(super) node_id: &'a str,
    pub(super) listen_addr: std::net::SocketAddr,
    pub(super) peers: &'a std::collections::BTreeMap<String, std::net::SocketAddr>,
    pub(super) key: &'a crate::ClusterKey,
    pub(super) state_dir: Option<std::path::PathBuf>,
    pub(super) tick_ms: u64,
    pub(super) snapshot_threshold: usize,
    pub(super) preferred_leader: Option<&'a str>,
    pub(super) bootstrap_mode: crate::BootstrapMode,
}

pub(super) fn build_node_config(setup: &NodeSetup<'_>) -> crate::ConsensusNodeConfig {
    crate::ConsensusNodeConfig {
        group_name: setup.group_name.to_owned(),
        command_schema: "test.kv.v1".to_owned(),
        node_id: setup.node_id.to_owned(),
        listen_addr: setup.listen_addr,
        peers: setup.peers.clone(),
        key: setup.key.clone(),
        state_dir: setup.state_dir.clone(),
        tick: std::time::Duration::from_millis(setup.tick_ms),
        commit_timeout: std::time::Duration::from_secs(5),
        snapshot_threshold: setup.snapshot_threshold,
        preferred_leader: setup.preferred_leader.map(ToOwned::to_owned),
        bootstrap_mode: setup.bootstrap_mode,
        rebuild_on_empty: false,
        relay_policy: crate::MeshRelayPolicy::Disabled,
    }
}

pub(super) async fn wait_for_ready_leader(
    nodes: &[crate::ConsensusNode],
    preferred_id: Option<&str>,
    max_polls: usize,
    poll_ms: u64,
) -> Result<usize, String> {
    for _ in 0..max_polls {
        for (idx, node) in nodes.iter().enumerate() {
            let t = node.telemetry();
            if t.leader_ready && preferred_id.is_none_or(|wanted| t.node_id == wanted) {
                return Ok(idx);
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(poll_ms)).await;
    }
    Err("cluster did not elect expected ready leader".to_owned())
}

#[test]
fn tampered_wire_frame_is_rejected_as_unauthenticated() -> Result<(), String> {
    let key = crate::ClusterKey::from_secret(&[0x11_u8; 32]).map_err(|e| e.to_string())?;
    let wrong_key = crate::ClusterKey::from_secret(&[0x22_u8; 32]).map_err(|e| e.to_string())?;
    let frame = crate::protocol::WireFrame {
        envelope: molten_raft_core::model::ReplicaMessageEnvelope {
            group_binding_ref: crate::labeled_ref("group", "g"),
            service_generation: 1,
            from: "voter-a".to_owned(),
            to: "voter-b".to_owned(),
            message: molten_raft_core::model::Message::TimeoutNow {
                term: 3,
                leader_id: "voter-a".to_owned(),
                config_epoch: 1,
                fencing_epoch: 1,
            },
        },
        command_payloads: std::collections::BTreeMap::new(),
        snapshot_bytes: None,
        sender_seeded: true,
        bootstrap_seed: false,
        genesis_seed: None,
    };
    let encoded = crate::protocol::encode_frame(&key, &frame).map_err(|e| e.to_string())?;
    let decoded = crate::protocol::decode_frame(&key, &encoded).map_err(|e| e.to_string())?;
    assert_eq!(decoded.envelope.from, "voter-a");
    assert!(crate::protocol::decode_frame(&wrong_key, &encoded).is_err());
    Ok(())
}
