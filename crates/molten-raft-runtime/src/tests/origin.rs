//! Genesis bootstrap seeding and snapshot-derived fencing-token durability tests.

async fn verify_fenced_proposals(node_a: &crate::ConsensusNode) -> Result<(), String> {
    let ta = node_a.telemetry();
    let active_fence = ta.fencing_token.ok_or("missing active fencing token")?;
    let stale_err = node_a
        .propose_fenced(
            crate::FenceExpectation {
                term: ta.term,
                fence: active_fence.saturating_sub(1),
            },
            crate::labeled_ref(crate::RefDomain("req"), "stale"),
            b"bad".to_vec(),
            std::time::Duration::from_secs(2),
        )
        .await
        .err()
        .ok_or("expected stale fence rejection")?;
    assert!(matches!(stale_err, crate::NodeError::StaleFence { .. }), "got {stale_err:?}");

    let payload = serde_json::to_vec(&("post".to_owned(), "ok".to_owned())).map_err(|e| e.to_string())?;
    let outcome = node_a
        .propose_fenced(
            crate::FenceExpectation {
                term: ta.term,
                fence: active_fence,
            },
            crate::labeled_ref(crate::RefDomain("req"), "ok"),
            payload,
            std::time::Duration::from_secs(5),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(outcome.fencing_token, active_fence);
    assert_eq!(outcome.response, b"ok");
    Ok(())
}

#[tokio::test]
async fn genesis_bootstrap_seeding_blocks_unseeded_quorum_and_seeds_followers() -> Result<(), String> {
    let key = crate::ClusterKey::from_secret(&[0x99_u8; 32]).map_err(|e| e.to_string())?;
    let addrs = [
        super::free_udp_addr()?,
        super::free_udp_addr()?,
        super::free_udp_addr()?,
    ];
    let names = ["seed-a", "follower-b", "follower-c"];
    let peers: std::collections::BTreeMap<String, std::net::SocketAddr> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();

    let sm_a = std::sync::Arc::new(super::KvStateMachine::default());
    sm_a.entries.lock().map_err(|_| "lock poisoned")?.insert("pre".to_owned(), "seeded".to_owned());
    let sm_b = std::sync::Arc::new(super::KvStateMachine::default());
    let sm_c = std::sync::Arc::new(super::KvStateMachine::default());

    let mk_cfg = |idx: usize, is_seed: bool| -> Result<crate::ConsensusNodeConfig, String> {
        Ok(super::build_node_config(&super::NodeSetup {
            group_name: "test-genesis-seed",
            node_id: names.get(idx).copied().ok_or("name")?,
            listen_addr: *addrs.get(idx).ok_or("addr")?,
            peers: &peers,
            key: &key,
            state_dir: None,
            tick_ms: 25,
            snapshot_threshold: 64,
            preferred_leader: None,
            bootstrap_mode: crate::BootstrapMode::GenesisSeed { is_seed },
        }))
    };

    let node_b = crate::ConsensusNode::start(
        mk_cfg(1, false)?,
        std::sync::Arc::clone(&sm_b) as std::sync::Arc<dyn crate::RaftStateMachine>,
    )
    .await
    .map_err(|e| e.to_string())?;
    let node_c = crate::ConsensusNode::start(
        mk_cfg(2, false)?,
        std::sync::Arc::clone(&sm_c) as std::sync::Arc<dyn crate::RaftStateMachine>,
    )
    .await
    .map_err(|e| e.to_string())?;

    tokio::time::sleep(std::time::Duration::from_millis(450)).await;
    assert_eq!(node_b.telemetry().term, 0);
    assert_eq!(node_c.telemetry().term, 0);
    assert!(!node_b.telemetry().seeded);
    assert!(!node_c.telemetry().seeded);

    let node_a = crate::ConsensusNode::start(
        mk_cfg(0, true)?,
        std::sync::Arc::clone(&sm_a) as std::sync::Arc<dyn crate::RaftStateMachine>,
    )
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
    verify_fenced_proposals(&node_a).await?;

    node_a.shutdown().await;
    node_b.shutdown().await;
    node_c.shutdown().await;
    Ok(())
}

async fn verify_follower_c_restart_and_legacy_recovery(
    cfg_c: crate::ConsensusNodeConfig,
    dir_c_path: &std::path::Path,
    leader_telemetry: &crate::NodeTelemetry,
    expected_token: u64,
) -> Result<(), String> {
    let loaded = {
        let store_c = crate::RedbLogStore::open(dir_c_path).map_err(|e| e.to_string())?;
        store_c.load_metadata().map_err(|e| e.to_string())?
    };
    let persisted_snap = loaded.snapshot.ok_or("missing persisted snapshot on follower-c")?;
    assert_eq!(persisted_snap.last_included_index, 1);
    assert_eq!(persisted_snap.last_included_term, leader_telemetry.term);
    let mut persisted_hard = loaded.hard_state.ok_or("missing persisted hard state on follower-c")?;
    assert_eq!(persisted_hard.highest_fencing_token, expected_token);
    assert_eq!(persisted_hard.term_start_index, Some(1));
    assert_eq!(persisted_hard.term_start_entry_ref, leader_telemetry.term_start_entry_ref);
    assert_eq!(persisted_hard.term_fencing_token, Some(expected_token));

    let sm_c_restarted = std::sync::Arc::new(super::KvStateMachine::default());
    let node_c_restarted = crate::ConsensusNode::start(
        cfg_c.clone(),
        std::sync::Arc::clone(&sm_c_restarted) as std::sync::Arc<dyn crate::RaftStateMachine>,
    )
    .await
    .map_err(|e| e.to_string())?;
    let tc_restarted = node_c_restarted.telemetry();
    assert_eq!(sm_c_restarted.get("pre").as_deref(), Some("seeded"));
    assert_eq!(tc_restarted.fencing_token, Some(expected_token));
    assert_eq!(tc_restarted.term_start_index, Some(1));
    assert_eq!(tc_restarted.term_start_entry_ref, leader_telemetry.term_start_entry_ref);
    assert_eq!(tc_restarted.highest_fencing_token, expected_token);
    node_c_restarted.shutdown().await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    persisted_hard.highest_fencing_token = 0;
    persisted_hard.term_start_index = None;
    persisted_hard.term_start_entry_ref = None;
    persisted_hard.term_fencing_token = None;
    {
        let store_c = crate::RedbLogStore::open(dir_c_path).map_err(|e| e.to_string())?;
        store_c.save_hard_state(&persisted_hard).map_err(|e| e.to_string())?;
    }

    let sm_c_recovered = std::sync::Arc::new(super::KvStateMachine::default());
    let node_c_recovered = crate::ConsensusNode::start(
        cfg_c,
        std::sync::Arc::clone(&sm_c_recovered) as std::sync::Arc<dyn crate::RaftStateMachine>,
    )
    .await
    .map_err(|e| e.to_string())?;
    let tc_recovered = node_c_recovered.telemetry();
    assert_eq!(sm_c_recovered.get("pre").as_deref(), Some("seeded"));
    assert_eq!(tc_recovered.fencing_token, Some(expected_token));
    assert_eq!(tc_recovered.term_start_index, Some(1));
    assert_eq!(tc_recovered.term_start_entry_ref, leader_telemetry.term_start_entry_ref);
    assert_eq!(tc_recovered.highest_fencing_token, expected_token);
    node_c_recovered.shutdown().await;
    Ok(())
}

async fn start_and_wait_for_follower_c_snapshot(
    cfg_c: &crate::ConsensusNodeConfig,
    ta: &crate::NodeTelemetry,
    expected_token: u64,
) -> Result<crate::ConsensusNode, String> {
    let sm_c = std::sync::Arc::new(super::KvStateMachine::default());
    let node_c = crate::ConsensusNode::start(
        cfg_c.clone(),
        std::sync::Arc::clone(&sm_c) as std::sync::Arc<dyn crate::RaftStateMachine>,
    )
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
    Ok(node_c)
}

#[tokio::test]
async fn genesis_snapshot_restore_populates_and_persists_fencing_token_on_follower() -> Result<(), String> {
    let key = crate::ClusterKey::from_secret(&[0xA4_u8; 32]).map_err(|e| e.to_string())?;
    let dirs = [
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
    ];
    let addrs = [
        super::free_udp_addr()?,
        super::free_udp_addr()?,
        super::free_udp_addr()?,
    ];
    let names = ["seed-a", "follower-b", "follower-c"];
    let peers: std::collections::BTreeMap<String, std::net::SocketAddr> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();
    let sm_a = std::sync::Arc::new(super::KvStateMachine::default());
    sm_a.entries.lock().map_err(|_| "lock poisoned")?.insert("pre".to_owned(), "seeded".to_owned());
    let sm_b = std::sync::Arc::new(super::KvStateMachine::default());

    let mk_cfg = |idx: usize, is_seed: bool| -> Result<crate::ConsensusNodeConfig, String> {
        Ok(super::build_node_config(&super::NodeSetup {
            group_name: "test-genesis-snapshot-fence",
            node_id: names.get(idx).copied().ok_or("name")?,
            listen_addr: *addrs.get(idx).ok_or("addr")?,
            peers: &peers,
            key: &key,
            state_dir: Some(dirs.get(idx).ok_or("dir")?.path().to_path_buf()),
            tick_ms: 25,
            snapshot_threshold: 64,
            preferred_leader: None,
            bootstrap_mode: crate::BootstrapMode::GenesisSeed { is_seed },
        }))
    };

    let node_a = crate::ConsensusNode::start(
        mk_cfg(0, true)?,
        std::sync::Arc::clone(&sm_a) as std::sync::Arc<dyn crate::RaftStateMachine>,
    )
    .await
    .map_err(|e| e.to_string())?;
    let node_b = crate::ConsensusNode::start(
        mk_cfg(1, false)?,
        std::sync::Arc::clone(&sm_b) as std::sync::Arc<dyn crate::RaftStateMachine>,
    )
    .await
    .map_err(|e| e.to_string())?;

    let mut is_leader_ready = false;
    for _ in 0..160 {
        if node_a.telemetry().leader_ready && sm_b.get("pre").as_deref() == Some("seeded") {
            is_leader_ready = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    assert!(is_leader_ready, "seed-a did not become ready leader with genesis snapshot");

    let ta = node_a.telemetry();
    assert_eq!(ta.commit_index, 1);
    assert_eq!(ta.last_log_index, 1);
    let expected_token = crate::member::compute_fencing_token(molten_raft_core::model::LogPosition {
        index: 1,
        term: ta.term,
    })
    .map_err(|e| e.to_string())?;
    assert_eq!(ta.fencing_token, Some(expected_token));
    assert_eq!(ta.term_start_index, Some(1));
    assert!(ta.term_start_entry_ref.is_some());

    let cfg_c = mk_cfg(2, false)?;
    let node_c = start_and_wait_for_follower_c_snapshot(&cfg_c, &ta, expected_token).await?;
    node_c.shutdown().await;
    node_b.shutdown().await;
    node_a.shutdown().await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    let dir_c_path = dirs.get(2).ok_or("dir c")?.path();
    verify_follower_c_restart_and_legacy_recovery(cfg_c, dir_c_path, &ta, expected_token).await
}
