//! Live multi-node Iroh QUIC + Redb integration tests for `molten-raft-runtime`.

use crate::RaftStateMachine;

#[derive(Default)]
struct KvStateMachine {
    entries: std::sync::Mutex<std::collections::BTreeMap<String, String>>,
}

impl KvStateMachine {
    fn get(&self, key: &str) -> Option<String> {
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

fn free_udp_addr() -> Result<std::net::SocketAddr, String> {
    let sock =
        std::net::UdpSocket::bind(std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0))
            .map_err(|err| err.to_string())?;
    sock.local_addr().map_err(|err| err.to_string())
}

#[tokio::test]
async fn three_node_iroh_redb_cluster_elects_replicates_and_transfers_leadership() -> Result<(), String> {
    let key = crate::ClusterKey::from_secret(&[0x42_u8; 32]).map_err(|e| e.to_string())?;
    let dirs = [
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
    ];
    let addrs = [free_udp_addr()?, free_udp_addr()?, free_udp_addr()?];
    let names = ["voter-a", "voter-b", "voter-c"];

    let peers: std::collections::BTreeMap<String, std::net::SocketAddr> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();

    let sms = [
        std::sync::Arc::new(KvStateMachine::default()),
        std::sync::Arc::new(KvStateMachine::default()),
        std::sync::Arc::new(KvStateMachine::default()),
    ];

    let mut nodes = Vec::with_capacity(names.len());
    for ((name, addr), (dir, sm)) in names.iter().zip(addrs.iter()).zip(dirs.iter().zip(sms.iter())) {
        let cfg = crate::RaftNodeConfig {
            group_name: "test-iroh-raft".to_owned(),
            command_schema: "test.kv.v1".to_owned(),
            node_id: (*name).to_owned(),
            listen_addr: *addr,
            peers: peers.clone(),
            key: key.clone(),
            state_dir: Some(dir.path().to_path_buf()),
            tick: std::time::Duration::from_millis(30),
            commit_timeout: std::time::Duration::from_secs(5),
            snapshot_threshold: 64,
            preferred_leader: Some("voter-a".to_owned()),
            bootstrap_mode: crate::BootstrapMode::Immediate,
            rebuild_on_empty: false,
            relay_policy: crate::MeshRelayPolicy::Disabled,
        };
        let sm_dyn: std::sync::Arc<dyn RaftStateMachine> =
            std::sync::Arc::clone(sm) as std::sync::Arc<dyn RaftStateMachine>;
        let node = crate::RaftNode::start(cfg, sm_dyn).await.map_err(|e| e.to_string())?;
        nodes.push(node);
    }

    // Wait for preferred leader election (voter-a) via Pre-Vote or §3.10 TransferLeadership.
    let mut elected_idx = None;
    for _ in 0..160 {
        for (i, node) in nodes.iter().enumerate() {
            let t = node.telemetry();
            if t.leader_ready && t.node_id == "voter-a" {
                elected_idx = Some(i);
                break;
            }
        }
        if elected_idx.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let leader_idx = elected_idx.ok_or_else(|| "voter-a did not become ready leader".to_owned())?;

    let payload = serde_json::to_vec(&("alpha".to_owned(), "42".to_owned())).map_err(|e| e.to_string())?;
    let outcome = nodes
        .get(leader_idx)
        .ok_or("missing leader")?
        .propose(crate::labeled_ref("req", "1"), payload, std::time::Duration::from_secs(5))
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(outcome.response, b"42");
    assert!(outcome.fencing_token > 0);

    // Wait for all 3 state machines to apply "alpha" = "42".
    for _ in 0..60 {
        if sms.iter().all(|sm| sm.get("alpha").as_deref() == Some("42")) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    for (idx, sm) in sms.iter().enumerate() {
        assert_eq!(sm.get("alpha").as_deref(), Some("42"), "voter {idx} did not apply replicated command");
    }

    // Explicitly transfer leadership from voter-a to voter-b via §3.10 TimeoutNow!
    nodes
        .get(leader_idx)
        .ok_or("missing leader")?
        .transfer_leadership("voter-b".to_owned())
        .await
        .map_err(|e| e.to_string())?;

    let mut is_voter_b_led = false;
    for _ in 0..80 {
        let t = nodes.get(1).ok_or("missing voter-b")?.telemetry();
        if t.role == "leader" && t.leadership_transfers_accepted >= 1 {
            is_voter_b_led = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    assert!(is_voter_b_led, "voter-b did not accept §3.10 TimeoutNow transfer");

    for node in &nodes {
        node.shutdown().await;
    }
    Ok(())
}

#[test]
fn tampered_wire_frame_is_rejected_as_unauthenticated() -> Result<(), String> {
    let key = crate::ClusterKey::from_secret(&[0x11_u8; 32]).map_err(|e| e.to_string())?;
    let wrong_key = crate::ClusterKey::from_secret(&[0x22_u8; 32]).map_err(|e| e.to_string())?;
    let frame = crate::protocol::RuntimeFrame {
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

#[tokio::test]
async fn lagging_follower_catches_up_via_iroh_snapshot_and_survives_redb_restart() -> Result<(), String> {
    let key = crate::ClusterKey::from_secret(&[0x77_u8; 32]).map_err(|e| e.to_string())?;
    let dirs = [
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
    ];
    let addrs = [free_udp_addr()?, free_udp_addr()?, free_udp_addr()?];
    let names = ["voter-a", "voter-b", "voter-c"];

    let peers: std::collections::BTreeMap<String, std::net::SocketAddr> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();

    let sms = [
        std::sync::Arc::new(KvStateMachine::default()),
        std::sync::Arc::new(KvStateMachine::default()),
        std::sync::Arc::new(KvStateMachine::default()),
    ];

    let mut nodes = Vec::with_capacity(2);
    for i in 0..2 {
        let cfg = crate::RaftNodeConfig {
            group_name: "test-iroh-snapshot".to_owned(),
            command_schema: "test.kv.v1".to_owned(),
            node_id: names.get(i).copied().ok_or("name")?.to_owned(),
            listen_addr: *addrs.get(i).ok_or("addr")?,
            peers: peers.clone(),
            key: key.clone(),
            state_dir: Some(dirs.get(i).ok_or("dir")?.path().to_path_buf()),
            tick: std::time::Duration::from_millis(30),
            commit_timeout: std::time::Duration::from_secs(5),
            snapshot_threshold: 4,
            preferred_leader: None,
            bootstrap_mode: crate::BootstrapMode::Immediate,
            rebuild_on_empty: false,
            relay_policy: crate::MeshRelayPolicy::Disabled,
        };
        let sm_dyn: std::sync::Arc<dyn RaftStateMachine> =
            std::sync::Arc::clone(sms.get(i).ok_or("sm")?) as std::sync::Arc<dyn RaftStateMachine>;
        nodes.push(crate::RaftNode::start(cfg, sm_dyn).await.map_err(|e| e.to_string())?);
    }

    // Wait for 2-of-3 quorum leader while voter-c is still offline.
    let mut leader_idx = None;
    for _ in 0..120 {
        for (i, node) in nodes.iter().enumerate() {
            if node.telemetry().leader_ready {
                leader_idx = Some(i);
                break;
            }
        }
        if leader_idx.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    let leader_idx = leader_idx.ok_or_else(|| "2-of-3 quorum did not elect leader".to_owned())?;

    // Commit 8 entries so snapshot compaction (threshold = 4) fires on the leader.
    for n in 0_u32..8 {
        let payload = serde_json::to_vec(&(format!("k{n}"), format!("v{n}"))).map_err(|e| e.to_string())?;
        let _ = nodes
            .get(leader_idx)
            .ok_or("leader")?
            .propose(crate::labeled_ref("snap-req", &n.to_string()), payload, std::time::Duration::from_secs(5))
            .await
            .map_err(|e| e.to_string())?;
    }

    // Bring voter-c online late — it must catch up via InstallSnapshot + tail over Iroh QUIC.
    let cfg_c = crate::RaftNodeConfig {
        group_name: "test-iroh-snapshot".to_owned(),
        command_schema: "test.kv.v1".to_owned(),
        node_id: "voter-c".to_owned(),
        listen_addr: *addrs.get(2).ok_or("addr c")?,
        peers: peers.clone(),
        key: key.clone(),
        state_dir: Some(dirs.get(2).ok_or("dir c")?.path().to_path_buf()),
        tick: std::time::Duration::from_millis(30),
        commit_timeout: std::time::Duration::from_secs(5),
        snapshot_threshold: 4,
        preferred_leader: None,
        bootstrap_mode: crate::BootstrapMode::Immediate,
        rebuild_on_empty: false,
        relay_policy: crate::MeshRelayPolicy::Disabled,
    };
    let sm_c_dyn: std::sync::Arc<dyn RaftStateMachine> =
        std::sync::Arc::clone(sms.get(2).ok_or("sm c")?) as std::sync::Arc<dyn RaftStateMachine>;
    let node_c = crate::RaftNode::start(cfg_c.clone(), sm_c_dyn).await.map_err(|e| e.to_string())?;

    let mut is_caught_up = false;
    for _ in 0..160 {
        let t = node_c.telemetry();
        if t.snapshots_installed >= 1 && sms.get(2).ok_or("sm c")?.get("k7").as_deref() == Some("v7") {
            is_caught_up = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    assert!(is_caught_up, "voter-c did not install snapshot and catch up to k7=v7");

    // Shut down voter-c and restart it against the same Redb directory with a fresh state machine.
    node_c.shutdown().await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let sm_c_restarted = std::sync::Arc::new(KvStateMachine::default());
    let sm_c_restarted_dyn: std::sync::Arc<dyn RaftStateMachine> =
        std::sync::Arc::clone(&sm_c_restarted) as std::sync::Arc<dyn RaftStateMachine>;
    let node_c_restarted = crate::RaftNode::start(cfg_c, sm_c_restarted_dyn).await.map_err(|e| e.to_string())?;

    assert_eq!(
        sm_c_restarted.get("k0").as_deref(),
        Some("v0"),
        "restarted voter-c did not restore snapshot from Redb"
    );
    assert_eq!(
        sm_c_restarted.get("k7").as_deref(),
        Some("v7"),
        "restarted voter-c did not replay post-snapshot tail from Redb"
    );

    node_c_restarted.shutdown().await;
    for node in &nodes {
        node.shutdown().await;
    }
    Ok(())
}

#[tokio::test]
async fn genesis_bootstrap_seeding_blocks_unseeded_quorum_and_seeds_followers() -> Result<(), String> {
    let key = crate::ClusterKey::from_secret(&[0x99_u8; 32]).map_err(|e| e.to_string())?;
    let addrs = [free_udp_addr()?, free_udp_addr()?, free_udp_addr()?];
    let names = ["seed-a", "follower-b", "follower-c"];

    let peers: std::collections::BTreeMap<String, std::net::SocketAddr> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();

    let sm_a = std::sync::Arc::new(KvStateMachine::default());
    sm_a.entries.lock().map_err(|_| "lock poisoned")?.insert("pre".to_owned(), "seeded".to_owned());
    let sm_b = std::sync::Arc::new(KvStateMachine::default());
    let sm_c = std::sync::Arc::new(KvStateMachine::default());

    let mk_cfg = |idx: usize, is_seed: bool| -> Result<crate::RaftNodeConfig, String> {
        Ok(crate::RaftNodeConfig {
            group_name: "test-genesis-seed".to_owned(),
            command_schema: "test.kv.v1".to_owned(),
            node_id: names.get(idx).copied().ok_or("name")?.to_owned(),
            listen_addr: *addrs.get(idx).ok_or("addr")?,
            peers: peers.clone(),
            key: key.clone(),
            state_dir: None,
            tick: std::time::Duration::from_millis(25),
            commit_timeout: std::time::Duration::from_secs(5),
            snapshot_threshold: 64,
            preferred_leader: None,
            bootstrap_mode: crate::BootstrapMode::GenesisSeed { is_seed },
            rebuild_on_empty: false,
            relay_policy: crate::MeshRelayPolicy::Disabled,
        })
    };

    // Start the two empty followers FIRST — they must NOT form a leader over empty state!
    let node_b =
        crate::RaftNode::start(mk_cfg(1, false)?, std::sync::Arc::clone(&sm_b) as std::sync::Arc<dyn RaftStateMachine>)
            .await
            .map_err(|e| e.to_string())?;
    let node_c =
        crate::RaftNode::start(mk_cfg(2, false)?, std::sync::Arc::clone(&sm_c) as std::sync::Arc<dyn RaftStateMachine>)
            .await
            .map_err(|e| e.to_string())?;

    tokio::time::sleep(std::time::Duration::from_millis(450)).await;
    assert_eq!(node_b.telemetry().term, 0);
    assert_eq!(node_c.telemetry().term, 0);
    assert!(!node_b.telemetry().seeded);
    assert!(!node_c.telemetry().seeded);

    // Now start seed-a with pre-existing data!
    let node_a =
        crate::RaftNode::start(mk_cfg(0, true)?, std::sync::Arc::clone(&sm_a) as std::sync::Arc<dyn RaftStateMachine>)
            .await
            .map_err(|e| e.to_string())?;

    let mut is_ready = false;
    for _ in 0..160 {
        let ta = node_a.telemetry();
        if ta.leader_ready
            && sm_b.get("pre").as_deref() == Some("seeded")
            && sm_c.get("pre").as_deref() == Some("seeded")
        {
            is_ready = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    assert!(is_ready, "seed-a did not elect and seed followers b & c with pre=seeded");

    let ta = node_a.telemetry();
    let active_fence = ta.fencing_token.ok_or("missing active fencing token")?;
    let stale_err = node_a
        .propose_fenced(
            ta.term,
            active_fence.saturating_sub(1),
            crate::labeled_ref("req", "stale"),
            b"bad".to_vec(),
            std::time::Duration::from_secs(2),
        )
        .await
        .err()
        .ok_or("expected stale fence rejection")?;
    assert!(matches!(stale_err, crate::RuntimeError::StaleFence { .. }), "got {stale_err:?}");

    let payload = serde_json::to_vec(&("post".to_owned(), "ok".to_owned())).map_err(|e| e.to_string())?;
    let outcome = node_a
        .propose_fenced(
            ta.term,
            active_fence,
            crate::labeled_ref("req", "ok"),
            payload,
            std::time::Duration::from_secs(5),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(outcome.fencing_token, active_fence);
    assert_eq!(outcome.response, b"ok");

    node_a.shutdown().await;
    node_b.shutdown().await;
    node_c.shutdown().await;
    Ok(())
}

#[tokio::test]
async fn genesis_snapshot_restore_populates_and_persists_fencing_token_on_follower() -> Result<(), String> {
    let key = crate::ClusterKey::from_secret(&[0xA4_u8; 32]).map_err(|e| e.to_string())?;
    let dirs = [
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
    ];
    let addrs = [free_udp_addr()?, free_udp_addr()?, free_udp_addr()?];
    let names = ["seed-a", "follower-b", "follower-c"];

    let peers: std::collections::BTreeMap<String, std::net::SocketAddr> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();

    let sm_a = std::sync::Arc::new(KvStateMachine::default());
    sm_a.entries.lock().map_err(|_| "lock poisoned")?.insert("pre".to_owned(), "seeded".to_owned());
    let sm_b = std::sync::Arc::new(KvStateMachine::default());
    let sm_c = std::sync::Arc::new(KvStateMachine::default());

    let mk_cfg = |idx: usize, is_seed: bool| -> Result<crate::RaftNodeConfig, String> {
        Ok(crate::RaftNodeConfig {
            group_name: "test-genesis-snapshot-fence".to_owned(),
            command_schema: "test.kv.v1".to_owned(),
            node_id: names.get(idx).copied().ok_or("name")?.to_owned(),
            listen_addr: *addrs.get(idx).ok_or("addr")?,
            peers: peers.clone(),
            key: key.clone(),
            state_dir: Some(dirs.get(idx).ok_or("dir")?.path().to_path_buf()),
            tick: std::time::Duration::from_millis(25),
            commit_timeout: std::time::Duration::from_secs(5),
            snapshot_threshold: 64,
            preferred_leader: None,
            bootstrap_mode: crate::BootstrapMode::GenesisSeed { is_seed },
            rebuild_on_empty: false,
            relay_policy: crate::MeshRelayPolicy::Disabled,
        })
    };

    // Start only seed-a and follower-b so seed-a commits index 1 and compacts it into the
    // genesis snapshot (last_included_index == 1) before follower-c ever joins.
    let node_a =
        crate::RaftNode::start(mk_cfg(0, true)?, std::sync::Arc::clone(&sm_a) as std::sync::Arc<dyn RaftStateMachine>)
            .await
            .map_err(|e| e.to_string())?;
    let node_b =
        crate::RaftNode::start(mk_cfg(1, false)?, std::sync::Arc::clone(&sm_b) as std::sync::Arc<dyn RaftStateMachine>)
            .await
            .map_err(|e| e.to_string())?;

    let mut is_leader_ready = false;
    for _ in 0..160 {
        let ta = node_a.telemetry();
        if ta.leader_ready && sm_b.get("pre").as_deref() == Some("seeded") {
            is_leader_ready = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    assert!(is_leader_ready, "seed-a did not become ready leader with genesis snapshot");

    let ta = node_a.telemetry();
    assert_eq!(ta.commit_index, 1);
    assert_eq!(ta.last_log_index, 1);
    let expected_token = crate::member::compute_fencing_token(ta.term, 1).map_err(|e| e.to_string())?;
    assert_eq!(ta.fencing_token, Some(expected_token));
    assert_eq!(ta.term_start_index, Some(1));
    assert!(ta.term_start_entry_ref.is_some());

    // Now start follower-c. Because seed-a already compacted index 1, follower-c must catch up
    // through InstallSnapshot / RestoreApplicationSnapshot at last_included_index == 1.
    let cfg_c = mk_cfg(2, false)?;
    let node_c =
        crate::RaftNode::start(cfg_c.clone(), std::sync::Arc::clone(&sm_c) as std::sync::Arc<dyn RaftStateMachine>)
            .await
            .map_err(|e| e.to_string())?;

    let mut is_follower_c_restored = false;
    for _ in 0..160 {
        let tc = node_c.telemetry();
        if tc.seeded && tc.snapshots_installed >= 1 && sm_c.get("pre").as_deref() == Some("seeded") {
            is_follower_c_restored = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    assert!(is_follower_c_restored, "follower-c did not restore genesis snapshot");

    let tc = node_c.telemetry();
    assert_eq!(tc.term, ta.term);
    assert_eq!(tc.commit_index, 1);
    assert_eq!(tc.leader_id.as_deref(), Some("seed-a"));
    assert_eq!(tc.fencing_token, Some(expected_token));
    assert_eq!(tc.term_start_index, Some(1));
    assert_eq!(tc.term_start_entry_ref, ta.term_start_entry_ref);
    assert_eq!(tc.highest_fencing_token, expected_token);

    // Stop all nodes so restart assertions prove durability without peer traffic.
    node_c.shutdown().await;
    node_b.shutdown().await;
    node_a.shutdown().await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    // Verify the snapshot-derived fence was durably persisted in Redb hard state.
    let dir_c_path = dirs.get(2).ok_or("dir c")?.path();
    let loaded = {
        let store_c = crate::RedbRaftStore::open(dir_c_path).map_err(|e| e.to_string())?;
        store_c.load_metadata().map_err(|e| e.to_string())?
    };
    let persisted_snap = loaded.snapshot.ok_or("missing persisted snapshot on follower-c")?;
    assert_eq!(persisted_snap.last_included_index, 1);
    assert_eq!(persisted_snap.last_included_term, ta.term);
    let mut persisted_hard = loaded.hard_state.ok_or("missing persisted hard state on follower-c")?;
    assert_eq!(persisted_hard.highest_fencing_token, expected_token);
    assert_eq!(persisted_hard.term_start_index, Some(1));
    assert_eq!(persisted_hard.term_start_entry_ref, ta.term_start_entry_ref);
    assert_eq!(persisted_hard.term_fencing_token, Some(expected_token));

    // Restart follower-c offline and verify immediate fence recovery from Redb.
    let sm_c_restarted = std::sync::Arc::new(KvStateMachine::default());
    let node_c_restarted = crate::RaftNode::start(
        cfg_c.clone(),
        std::sync::Arc::clone(&sm_c_restarted) as std::sync::Arc<dyn RaftStateMachine>,
    )
    .await
    .map_err(|e| e.to_string())?;
    let tc_restarted = node_c_restarted.telemetry();
    assert_eq!(sm_c_restarted.get("pre").as_deref(), Some("seeded"));
    assert_eq!(tc_restarted.fencing_token, Some(expected_token));
    assert_eq!(tc_restarted.term_start_index, Some(1));
    assert_eq!(tc_restarted.term_start_entry_ref, ta.term_start_entry_ref);
    assert_eq!(tc_restarted.highest_fencing_token, expected_token);
    node_c_restarted.shutdown().await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    // Simulate a crash between PersistSnapshot and RestoreApplicationSnapshot (or upgrade from
    // pre-fix Redb) where snapshot exists at index 1 but hard_state lacks fence metadata.
    persisted_hard.highest_fencing_token = 0;
    persisted_hard.term_start_index = None;
    persisted_hard.term_start_entry_ref = None;
    persisted_hard.term_fencing_token = None;
    {
        let store_c = crate::RedbRaftStore::open(dir_c_path).map_err(|e| e.to_string())?;
        store_c.save_hard_state(&persisted_hard).map_err(|e| e.to_string())?;
    }

    let sm_c_recovered = std::sync::Arc::new(KvStateMachine::default());
    let node_c_recovered =
        crate::RaftNode::start(cfg_c, std::sync::Arc::clone(&sm_c_recovered) as std::sync::Arc<dyn RaftStateMachine>)
            .await
            .map_err(|e| e.to_string())?;
    let tc_recovered = node_c_recovered.telemetry();
    assert_eq!(sm_c_recovered.get("pre").as_deref(), Some("seeded"));
    assert_eq!(tc_recovered.fencing_token, Some(expected_token));
    assert_eq!(tc_recovered.term_start_index, Some(1));
    assert_eq!(tc_recovered.term_start_entry_ref, ta.term_start_entry_ref);
    assert_eq!(tc_recovered.highest_fencing_token, expected_token);
    node_c_recovered.shutdown().await;
    Ok(())
}
