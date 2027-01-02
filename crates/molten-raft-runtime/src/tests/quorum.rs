//! Three-node election, replication, leadership transfer, and snapshot catch-up tests.

async fn verify_replication_and_transfer(
    nodes: &[crate::ConsensusNode],
    sms: &[std::sync::Arc<super::KvStateMachine>; 3],
    leader_idx: usize,
) -> Result<(), String> {
    let payload = serde_json::to_vec(&("alpha".to_owned(), "42".to_owned())).map_err(|e| e.to_string())?;
    let outcome = nodes
        .get(leader_idx)
        .ok_or("missing leader")?
        .propose(crate::labeled_ref(crate::RefDomain("req"), "1"), payload, std::time::Duration::from_secs(5))
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(outcome.response, b"42");
    assert!(outcome.fencing_token > 0);

    for _ in 0..60 {
        if sms.iter().all(|sm| sm.get("alpha").as_deref() == Some("42")) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    for (idx, sm) in sms.iter().enumerate() {
        assert_eq!(sm.get("alpha").as_deref(), Some("42"), "voter {idx} did not apply replicated command");
    }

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
    Ok(())
}

#[tokio::test]
async fn three_node_iroh_redb_cluster_elects_replicates_and_transfers_leadership() -> Result<(), String> {
    let key = crate::ClusterKey::from_secret(&[0x42_u8; 32]).map_err(|e| e.to_string())?;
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
    let names = ["voter-a", "voter-b", "voter-c"];
    let peers: std::collections::BTreeMap<String, std::net::SocketAddr> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();
    let sms = [
        std::sync::Arc::new(super::KvStateMachine::default()),
        std::sync::Arc::new(super::KvStateMachine::default()),
        std::sync::Arc::new(super::KvStateMachine::default()),
    ];

    let mut nodes = Vec::with_capacity(names.len());
    for ((name, addr), (dir, sm)) in names.iter().zip(addrs.iter()).zip(dirs.iter().zip(sms.iter())) {
        let cfg = super::build_node_config(&super::NodeSetup {
            group_name: "test-iroh-raft",
            node_id: name,
            listen_addr: *addr,
            peers: &peers,
            key: &key,
            state_dir: Some(dir.path().to_path_buf()),
            tick_ms: 30,
            snapshot_threshold: 64,
            preferred_leader: Some("voter-a"),
            bootstrap_mode: crate::BootstrapMode::Immediate,
        });
        let sm_dyn: std::sync::Arc<dyn crate::RaftStateMachine> =
            std::sync::Arc::clone(sm) as std::sync::Arc<dyn crate::RaftStateMachine>;
        nodes.push(crate::ConsensusNode::start(cfg, sm_dyn).await.map_err(|e| e.to_string())?);
    }

    let leader_idx = super::wait_for_ready_leader(&nodes, Some("voter-a"), 160, 50).await?;
    verify_replication_and_transfer(&nodes, &sms, leader_idx).await?;
    for node in &nodes {
        node.shutdown().await;
    }
    Ok(())
}

async fn verify_lagging_follower_catchup_and_restart(
    cfg_c: crate::ConsensusNodeConfig,
    sm_c: &std::sync::Arc<super::KvStateMachine>,
) -> Result<(), String> {
    let sm_c_dyn: std::sync::Arc<dyn crate::RaftStateMachine> =
        std::sync::Arc::clone(sm_c) as std::sync::Arc<dyn crate::RaftStateMachine>;
    let node_c = crate::ConsensusNode::start(cfg_c.clone(), sm_c_dyn).await.map_err(|e| e.to_string())?;

    let mut is_caught_up = false;
    for _ in 0..160 {
        let t = node_c.telemetry();
        if t.snapshots_installed >= 1 && sm_c.get("k7").as_deref() == Some("v7") {
            is_caught_up = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    assert!(is_caught_up, "voter-c did not install snapshot and catch up to k7=v7");

    node_c.shutdown().await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let sm_c_restarted = std::sync::Arc::new(super::KvStateMachine::default());
    let sm_c_restarted_dyn: std::sync::Arc<dyn crate::RaftStateMachine> =
        std::sync::Arc::clone(&sm_c_restarted) as std::sync::Arc<dyn crate::RaftStateMachine>;
    let node_c_restarted = crate::ConsensusNode::start(cfg_c, sm_c_restarted_dyn).await.map_err(|e| e.to_string())?;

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
    let addrs = [
        super::free_udp_addr()?,
        super::free_udp_addr()?,
        super::free_udp_addr()?,
    ];
    let names = ["voter-a", "voter-b", "voter-c"];
    let peers: std::collections::BTreeMap<String, std::net::SocketAddr> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();
    let sms = [
        std::sync::Arc::new(super::KvStateMachine::default()),
        std::sync::Arc::new(super::KvStateMachine::default()),
        std::sync::Arc::new(super::KvStateMachine::default()),
    ];

    let mut nodes = Vec::with_capacity(2);
    for i in 0..2 {
        let cfg = super::build_node_config(&super::NodeSetup {
            group_name: "test-iroh-snapshot",
            node_id: names.get(i).copied().ok_or("name")?,
            listen_addr: *addrs.get(i).ok_or("addr")?,
            peers: &peers,
            key: &key,
            state_dir: Some(dirs.get(i).ok_or("dir")?.path().to_path_buf()),
            tick_ms: 30,
            snapshot_threshold: 4,
            preferred_leader: None,
            bootstrap_mode: crate::BootstrapMode::Immediate,
        });
        let sm_dyn: std::sync::Arc<dyn crate::RaftStateMachine> =
            std::sync::Arc::clone(sms.get(i).ok_or("sm")?) as std::sync::Arc<dyn crate::RaftStateMachine>;
        nodes.push(crate::ConsensusNode::start(cfg, sm_dyn).await.map_err(|e| e.to_string())?);
    }

    let leader_idx = super::wait_for_ready_leader(&nodes, None, 120, 40).await?;
    for n in 0_u32..8 {
        let payload = serde_json::to_vec(&(format!("k{n}"), format!("v{n}"))).map_err(|e| e.to_string())?;
        let _ = nodes
            .get(leader_idx)
            .ok_or("leader")?
            .propose(
                crate::labeled_ref(crate::RefDomain("snap-req"), &n.to_string()),
                payload,
                std::time::Duration::from_secs(5),
            )
            .await
            .map_err(|e| e.to_string())?;
    }

    let cfg_c = super::build_node_config(&super::NodeSetup {
        group_name: "test-iroh-snapshot",
        node_id: "voter-c",
        listen_addr: *addrs.get(2).ok_or("addr c")?,
        peers: &peers,
        key: &key,
        state_dir: Some(dirs.get(2).ok_or("dir c")?.path().to_path_buf()),
        tick_ms: 30,
        snapshot_threshold: 4,
        preferred_leader: None,
        bootstrap_mode: crate::BootstrapMode::Immediate,
    });
    verify_lagging_follower_catchup_and_restart(cfg_c, sms.get(2).ok_or("sm c")?).await?;
    for node in &nodes {
        node.shutdown().await;
    }
    Ok(())
}
