//! Distinct-process 3-node live Iroh+Redb Raft coordination cluster tests:
//! leader election, preferred-leader handoff, SIGKILL follower & leader failover,
//! quorum-loss refusal, `ReadMode::Linearizable`, `ReadMode::Lease` denial, and stale-fence denial.

// r[verify molten.coordination.replicated_raft_backend]

use super::support::*;
use super::worker::*;

async fn wait_for_node_leader(
    node: &molten_raft_runtime::ReplicatedCoordinationBackend,
    timeout: std::time::Duration,
) -> TestResult<u64> {
    const POLL_MS: u64 = 25;
    let raw_polls = timeout.as_millis().checked_div(u128::from(POLL_MS)).ok_or("invalid zero poll interval")?;
    let max_polls = usize::try_from(raw_polls).map_err(|_| "poll count overflow".to_owned())?.saturating_add(64);
    let result = tokio::time::timeout(timeout, async {
        for _ in 0..max_polls {
            let t = node.telemetry();
            if t.role == "leader" && t.leader_ready {
                return Some(t.term);
            }
            tokio::time::sleep(std::time::Duration::from_millis(POLL_MS)).await;
        }
        None
    })
    .await;
    match result {
        Ok(Some(term)) => Ok(term),
        Ok(None) | Err(_) => Err(format!("timed out waiting for node leader; telemetry={:?}", node.telemetry())),
    }
}

async fn wait_for_any_leader(
    nodes: &[Option<molten_raft_runtime::ReplicatedCoordinationBackend>],
    timeout: std::time::Duration,
) -> TestResult<(usize, u64)> {
    const POLL_MS: u64 = 25;
    let raw_polls = timeout.as_millis().checked_div(u128::from(POLL_MS)).ok_or("invalid zero poll interval")?;
    let max_polls = usize::try_from(raw_polls).map_err(|_| "poll count overflow".to_owned())?.saturating_add(64);
    let result = tokio::time::timeout(timeout, async {
        for _ in 0..max_polls {
            for (idx, slot) in nodes.iter().enumerate() {
                if let Some(node) = slot {
                    let t = node.telemetry();
                    if t.role == "leader" && t.leader_ready {
                        return Some((idx, t.term));
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(POLL_MS)).await;
        }
        None
    })
    .await;
    match result {
        Ok(Some(leader)) => Ok(leader),
        Ok(None) | Err(_) => Err("timed out waiting for ready Raft leader".to_owned()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_3node_live_raft_quorum_failover_and_quorum_loss_refusal() -> TestResult<()> {
    let work = tempfile::TempDir::new().map_err(|e| e.to_string())?;
    let dir_a = work.path().join("state-a");
    let dir_b = work.path().join("state-b");
    let dir_c = work.path().join("state-c");
    std::fs::create_dir_all(&dir_a).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir_b).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir_c).map_err(|e| e.to_string())?;

    let addr_a = free_udp_addr()?;
    let addr_b = free_udp_addr()?;
    let addr_c = free_udp_addr()?;
    let peers = std::collections::BTreeMap::from([
        ("mp-a".to_owned(), addr_a),
        ("mp-b".to_owned(), addr_b),
        ("mp-c".to_owned(), addr_c),
    ]);
    let secret_seed = 0x67u8;

    let child_b = spawn_raft_child(work.path(), ChildRaftConfig {
        group_name: "c3-mp-coord".to_owned(),
        node_id: "mp-b".to_owned(),
        listen_addr: addr_b,
        peers: peers.clone(),
        secret_seed,
        state_dir: dir_b,
        preferred_leader: Some("mp-a".to_owned()),
        ready_file: work.path().join("mp-b-ready.json"),
        stop_file: work.path().join("mp-b-stop"),
    })
    .await?;
    let child_c = spawn_raft_child(work.path(), ChildRaftConfig {
        group_name: "c3-mp-coord".to_owned(),
        node_id: "mp-c".to_owned(),
        listen_addr: addr_c,
        peers: peers.clone(),
        secret_seed,
        state_dir: dir_c,
        preferred_leader: Some("mp-a".to_owned()),
        ready_file: work.path().join("mp-c-ready.json"),
        stop_file: work.path().join("mp-c-stop"),
    })
    .await?;
    assert_ne!(child_b.ready.pid, child_c.ready.pid);

    let key = molten_raft_runtime::ClusterKey::from_secret(&[secret_seed; 32]).map_err(|e| e.to_string())?;
    let node_a = molten_raft_runtime::ReplicatedCoordinationBackend::start(molten_raft_runtime::RaftNodeConfig {
        group_name: "c3-mp-coord".to_owned(),
        command_schema: "aspen.coordination.v1".to_owned(),
        node_id: "mp-a".to_owned(),
        listen_addr: addr_a,
        peers,
        key,
        state_dir: Some(dir_a),
        tick: std::time::Duration::from_millis(30),
        commit_timeout: std::time::Duration::from_secs(4),
        snapshot_threshold: 64,
        preferred_leader: Some("mp-a".to_owned()),
        bootstrap_mode: molten_raft_runtime::BootstrapMode::Immediate,
        rebuild_on_empty: false,
        relay_policy: molten_raft_runtime::MeshRelayPolicy::Disabled,
    })
    .await
    .map_err(|e| e.to_string())?;

    let term_3 = wait_for_node_leader(&node_a, std::time::Duration::from_secs(12)).await?;
    let timeout = std::time::Duration::from_secs(4);

    // 1. Commit fenced lock across all 3 distinct OS processes.
    let (_, lock_a) = node_a
        .execute(
            molten_raft_runtime::labeled_ref("mp-req", "lock-a"),
            molten_raft_runtime::CoordinationCommand::AcquireLock {
                key: "k-mp".to_owned(),
                owner: "client-a".to_owned(),
                lease_ticks: 100,
                now_tick: 10,
            },
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    let fence_a = match lock_a {
        molten_raft_runtime::CoordinationOutcome::LockGranted { fence, .. } => fence,
        other => return Err(format!("expected LockGranted, got {other:?}")),
    };

    // Planted negative: ReadMode::Lease MUST deny fail-closed.
    let lease_err = node_a
        .read(
            molten_raft_runtime::labeled_ref("mp-read", "lease-deny"),
            molten_raft_runtime::molten_raft_core::model::ReadMode::Lease,
            timeout,
        )
        .await;
    let is_lease_denied =
        matches!(lease_err, Err(molten_raft_runtime::CoordinationBackendError::LeaseReadDenied { .. }));
    assert!(is_lease_denied, "expected LeaseReadDenied, got {lease_err:?}");

    // 2. SIGKILL distinct child process C -> surviving 2-of-3 quorum still commits & serves
    //    linearizable reads.
    let pid_b = child_b.ready.pid;
    let pid_c = child_c.ready.pid;
    child_c.kill_abruptly()?;

    let linear = node_a
        .read(
            molten_raft_runtime::labeled_ref("mp-read", "linear-2of3"),
            molten_raft_runtime::molten_raft_core::model::ReadMode::Linearizable,
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(linear.read_mode, "linearizable");
    assert_eq!(linear.execution_mode, molten_raft_runtime::CoordinationExecutionMode::ReplicatedRaft);
    assert!(linear.snapshot.locks.contains_key("k-mp"));

    let _ = node_a
        .execute(
            molten_raft_runtime::labeled_ref("mp-req", "expire"),
            molten_raft_runtime::CoordinationCommand::ExpireTick { now_tick: 120 },
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    let (_, lock_b) = node_a
        .execute(
            molten_raft_runtime::labeled_ref("mp-req", "lock-b"),
            molten_raft_runtime::CoordinationCommand::AcquireLock {
                key: "k-mp".to_owned(),
                owner: "client-b".to_owned(),
                lease_ticks: 100,
                now_tick: 120,
            },
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    let fence_b = match lock_b {
        molten_raft_runtime::CoordinationOutcome::LockGranted { fence, .. } => fence,
        other => return Err(format!("expected LockGranted for client-b, got {other:?}")),
    };
    assert!(fence_b > fence_a);

    // Planted negative: stale fence from client-a rejected deterministically.
    let stale_err = node_a
        .execute(
            molten_raft_runtime::labeled_ref("mp-req", "stale-a"),
            molten_raft_runtime::CoordinationCommand::RenewLock {
                key: "k-mp".to_owned(),
                owner: "client-a".to_owned(),
                fence: fence_a,
                lease_ticks: 50,
                now_tick: 125,
            },
            timeout,
        )
        .await;
    let is_stale_fence_denied = matches!(
        stale_err,
        Err(molten_raft_runtime::CoordinationBackendError::Denied(
            molten_raft_runtime::CoordinationDenial::StaleFenceToken { .. }
        ))
    );
    assert!(is_stale_fence_denied, "expected StaleFenceToken, got {stale_err:?}");

    // 3. Planted negative (quorum loss): SIGKILL child process B -> only 1-of-3 alive; both write
    //    commit AND linearizable read MUST refuse/fail-closed without quorum!
    child_b.kill_abruptly()?;
    let short_timeout = std::time::Duration::from_millis(600);
    let write_no_quorum = node_a
        .execute(
            molten_raft_runtime::labeled_ref("mp-req", "no-quorum-write"),
            molten_raft_runtime::CoordinationCommand::AcquireLock {
                key: "k-lost".to_owned(),
                owner: "client-c".to_owned(),
                lease_ticks: 50,
                now_tick: 130,
            },
            short_timeout,
        )
        .await;
    let is_no_quorum_write_refused = matches!(
        write_no_quorum,
        Err(molten_raft_runtime::CoordinationBackendError::Runtime(
            molten_raft_runtime::RuntimeError::Timeout(_)
                | molten_raft_runtime::RuntimeError::QuorumUnavailable { .. }
                | molten_raft_runtime::RuntimeError::LeadershipLost { .. }
        ))
    );
    assert!(is_no_quorum_write_refused, "expected quorum-loss write refusal, got {write_no_quorum:?}");

    let read_no_quorum = node_a
        .read(
            molten_raft_runtime::labeled_ref("mp-read", "no-quorum-linear"),
            molten_raft_runtime::molten_raft_core::model::ReadMode::Linearizable,
            short_timeout,
        )
        .await;
    let is_no_quorum_read_refused = matches!(
        read_no_quorum,
        Err(molten_raft_runtime::CoordinationBackendError::Runtime(
            molten_raft_runtime::RuntimeError::Timeout(_)
                | molten_raft_runtime::RuntimeError::QuorumUnavailable { .. }
                | molten_raft_runtime::RuntimeError::LeadershipLost { .. }
        ))
    );
    assert!(is_no_quorum_read_refused, "expected quorum-loss linearizable read refusal, got {read_no_quorum:?}");

    node_a.shutdown().await;

    let receipt = C3LiveReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "distinct_process_3node_live_raft_quorum_and_quorum_loss_refusal",
        initial_state: serde_json::json!({
            "parent_pid": std::process::id(),
            "child_b_pid": pid_b,
            "child_c_pid": pid_c,
            "initial_term": term_3,
        }),
        planted_fault: "lease_read + sigkill_1_peer + stale_fence + sigkill_2nd_peer_quorum_loss",
        observed_outcome: serde_json::json!({
            "lease_denied": is_lease_denied,
            "two_of_three_linearizable_ok": linear.snapshot.locks.contains_key("k-mp"),
            "stale_fence_rejected": is_stale_fence_denied,
            "no_quorum_write_refused": is_no_quorum_write_refused,
            "no_quorum_linear_read_refused": is_no_quorum_read_refused,
        }),
        pass_predicate: "distinct_pids && lease_denied && two_of_three_ok && stale_fence_rejected && quorum_loss_refused",
        passed: is_lease_denied && is_stale_fence_denied && is_no_quorum_write_refused && is_no_quorum_read_refused,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_raft_leader_kill_failover_advances_term_and_denies_local_only_linearizable() -> TestResult<()> {
    let key = molten_raft_runtime::ClusterKey::from_secret(&[0x71u8; 32]).map_err(|e| e.to_string())?;
    let dirs = [
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
    ];
    let addrs = [free_udp_addr()?, free_udp_addr()?, free_udp_addr()?];
    let names = ["lf-a", "lf-b", "lf-c"];
    let peers: std::collections::BTreeMap<String, _> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();
    let mut cluster: Vec<Option<molten_raft_runtime::ReplicatedCoordinationBackend>> = Vec::with_capacity(names.len());
    for ((name, addr), dir) in names.iter().zip(addrs.iter()).zip(dirs.iter()) {
        let backend = molten_raft_runtime::ReplicatedCoordinationBackend::start(molten_raft_runtime::RaftNodeConfig {
            group_name: "c3-leader-failover".to_owned(),
            command_schema: "aspen.coordination.v1".to_owned(),
            node_id: (*name).to_owned(),
            listen_addr: *addr,
            peers: peers.clone(),
            key: key.clone(),
            state_dir: Some(dir.path().to_path_buf()),
            tick: std::time::Duration::from_millis(30),
            commit_timeout: std::time::Duration::from_secs(5),
            snapshot_threshold: 64,
            preferred_leader: None,
            bootstrap_mode: molten_raft_runtime::BootstrapMode::Immediate,
            rebuild_on_empty: false,
            relay_policy: molten_raft_runtime::MeshRelayPolicy::Disabled,
        })
        .await
        .map_err(|e| e.to_string())?;
        cluster.push(Some(backend));
    }

    let (leader_idx, term_before) = wait_for_any_leader(&cluster, std::time::Duration::from_secs(10)).await?;
    let timeout = std::time::Duration::from_secs(5);
    let leader = cluster.get(leader_idx).and_then(Option::as_ref).ok_or("missing leader")?;
    let (_, job_a) = leader
        .execute(
            molten_raft_runtime::labeled_ref("lf-req", "job-a"),
            molten_raft_runtime::CoordinationCommand::ClaimJobOwnership {
                job_id: "dag-99".to_owned(),
                owner_id: "worker-a".to_owned(),
                dag_epoch: 1,
                lease_ticks: 50,
                now_tick: 10,
            },
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    let job_fence_a = match job_a {
        molten_raft_runtime::CoordinationOutcome::JobOwnershipClaimed(entry) => entry.fence,
        other => return Err(format!("expected JobOwnershipClaimed, got {other:?}")),
    };

    // Kill leader -> elect new leader in strictly higher term -> verify linearizable state + stale
    // fence denial.
    if let Some(slot) = cluster.get_mut(leader_idx)
        && let Some(dead) = slot.take()
    {
        dead.shutdown().await;
    }
    let (new_leader_idx, term_after) = wait_for_any_leader(&cluster, std::time::Duration::from_secs(10)).await?;
    assert_ne!(new_leader_idx, leader_idx);
    assert!(term_after > term_before, "failover leader term {term_after} must exceed {term_before}");

    let new_leader = cluster.get(new_leader_idx).and_then(Option::as_ref).ok_or("missing new leader")?;
    let post = new_leader
        .read(
            molten_raft_runtime::labeled_ref("lf-read", "post-failover"),
            molten_raft_runtime::molten_raft_core::model::ReadMode::Linearizable,
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(post.snapshot.jobs.get("dag-99").map(|j| j.owner_id.as_str()), Some("worker-a"));

    let _ = new_leader
        .execute(
            molten_raft_runtime::labeled_ref("lf-req", "exp"),
            molten_raft_runtime::CoordinationCommand::ExpireTick { now_tick: 70 },
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    let _ = new_leader
        .execute(
            molten_raft_runtime::labeled_ref("lf-req", "job-b"),
            molten_raft_runtime::CoordinationCommand::ClaimJobOwnership {
                job_id: "dag-99".to_owned(),
                owner_id: "worker-b".to_owned(),
                dag_epoch: 2,
                lease_ticks: 50,
                now_tick: 70,
            },
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    let stale_job = new_leader
        .execute(
            molten_raft_runtime::labeled_ref("lf-req", "stale-job-a"),
            molten_raft_runtime::CoordinationCommand::AdvanceJobStage {
                job_id: "dag-99".to_owned(),
                owner_id: "worker-a".to_owned(),
                fence: job_fence_a,
                stage_ref: molten_raft_runtime::labeled_ref("stage", "stale"),
            },
            timeout,
        )
        .await;
    let is_stale_job_denied = matches!(
        stale_job,
        Err(molten_raft_runtime::CoordinationBackendError::Denied(
            molten_raft_runtime::CoordinationDenial::StaleFenceToken { .. }
        ))
    );
    assert!(is_stale_job_denied, "expected StaleFenceToken on job stage advance, got {stale_job:?}");

    // Local-only coordination backend denies both Linearizable and Lease fail-closed.
    let local = molten_raft_runtime::LocalOnlyCoordinationBackend::new();
    let is_local_linear_denied = matches!(
        local.read_with_raft_mode(molten_raft_runtime::molten_raft_core::model::ReadMode::Linearizable),
        Err(molten_raft_runtime::CoordinationBackendError::LinearizableDeniedInLocalOnlyMode { .. })
    );
    let is_local_lease_denied = matches!(
        local.read_with_raft_mode(molten_raft_runtime::molten_raft_core::model::ReadMode::Lease),
        Err(molten_raft_runtime::CoordinationBackendError::LeaseReadDenied { .. })
    );
    assert!(is_local_linear_denied);
    assert!(is_local_lease_denied);

    for slot in &mut cluster {
        if let Some(node) = slot.take() {
            node.shutdown().await;
        }
    }

    let receipt = C3LiveReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "live_raft_leader_kill_failover_and_stale_fence_rejection",
        initial_state: serde_json::json!({"initial_leader_idx": leader_idx, "term_before": term_before}),
        planted_fault: "leader_crash + stale_job_fence + local_only_linearizable_attempt",
        observed_outcome: serde_json::json!({
            "new_leader_idx": new_leader_idx,
            "term_after": term_after,
            "stale_job_rejected": is_stale_job_denied,
            "local_only_denied": is_local_linear_denied && is_local_lease_denied,
        }),
        pass_predicate: "new_leader_idx != leader_idx && term_after > term_before && stale_job_rejected && local_only_denied",
        passed: new_leader_idx != leader_idx
            && term_after > term_before
            && is_stale_job_denied
            && is_local_linear_denied
            && is_local_lease_denied,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    Ok(())
}
