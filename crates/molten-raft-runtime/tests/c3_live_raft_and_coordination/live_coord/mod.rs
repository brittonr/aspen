//! Distinct-process 3-node live Iroh+Redb Raft coordination cluster tests:
//! leader election, preferred-leader handoff, SIGKILL follower & leader failover,
//! quorum-loss refusal, `ReadMode::Linearizable`, `ReadMode::Lease` denial, and stale-fence denial.

// r[verify molten.coordination.replicated_raft_backend]

#[path = "../cluster/handoff.rs"]
mod handoff;

use super::support::*;
use super::worker::*;

pub(super) async fn wait_for_node_leader(
    node: &molten_raft_runtime::ReplicatedCoordinationBackend,
    timeout: std::time::Duration,
) -> TestResult<u64> {
    const POLL_MS: u64 = 25;
    let raw_polls = timeout.as_millis().checked_div(u128::from(POLL_MS)).ok_or("invalid zero poll interval")?;
    let max_polls = usize::try_from(raw_polls).map_err(|_| "poll count overflow".to_owned())?.saturating_add(64);
    debug_assert!(max_polls >= 64);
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
        Ok(Some(term)) => {
            debug_assert!(term >= 1);
            Ok(term)
        }
        Ok(None) | Err(_) => Err(format!("timed out waiting for node leader; telemetry={:?}", node.telemetry())),
    }
}

struct DistinctProcessNodes {
    node_a: molten_raft_runtime::ReplicatedCoordinationBackend,
    child_b: SpawnedRaftChild,
    child_c: SpawnedRaftChild,
}

async fn start_distinct_process_nodes(work: &std::path::Path) -> TestResult<DistinctProcessNodes> {
    let dir_a = work.join("state-a");
    let dir_b = work.join("state-b");
    let dir_c = work.join("state-c");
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

    let child_b = spawn_raft_child(work, ChildRaftConfig {
        group_name: "c3-mp-coord".to_owned(),
        node_id: "mp-b".to_owned(),
        listen_addr: addr_b,
        peers: peers.clone(),
        secret_seed,
        state_dir: dir_b,
        preferred_leader: Some("mp-a".to_owned()),
        ready_file: work.join("mp-b-ready.json"),
        stop_file: work.join("mp-b-stop"),
    })
    .await?;
    let child_c = spawn_raft_child(work, ChildRaftConfig {
        group_name: "c3-mp-coord".to_owned(),
        node_id: "mp-c".to_owned(),
        listen_addr: addr_c,
        peers: peers.clone(),
        secret_seed,
        state_dir: dir_c,
        preferred_leader: Some("mp-a".to_owned()),
        ready_file: work.join("mp-c-ready.json"),
        stop_file: work.join("mp-c-stop"),
    })
    .await?;
    assert_ne!(child_b.ready.pid, child_c.ready.pid);
    assert_ne!(child_b.ready.pid, std::process::id());

    let key = molten_raft_runtime::ClusterKey::from_secret(&[secret_seed; 32]).map_err(|e| e.to_string())?;
    let node_a = molten_raft_runtime::ReplicatedCoordinationBackend::start(molten_raft_runtime::ConsensusNodeConfig {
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
    Ok(DistinctProcessNodes {
        node_a,
        child_b,
        child_c,
    })
}

async fn verify_two_of_three_and_stale_fence(
    node_a: &molten_raft_runtime::ReplicatedCoordinationBackend,
    fence_a: molten_raft_runtime::coordination::WireFenceToken,
    timeout: std::time::Duration,
) -> TestResult<(bool, bool)> {
    let linear = node_a
        .read(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("mp-read"), "linear-2of3"),
            molten_raft_runtime::molten_raft_core::model::ReadMode::Linearizable,
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(linear.read_mode, "linearizable");
    assert_eq!(linear.execution_mode, molten_raft_runtime::CoordinationExecutionMode::ReplicatedRaft);
    let has_lock = linear.snapshot.locks.contains_key("k-mp");
    assert!(has_lock);

    let _ = node_a
        .execute(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("mp-req"), "expire"),
            molten_raft_runtime::CoordinationCommand::ExpireTick { now_tick: 120 },
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    let (_, lock_b) = node_a
        .execute(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("mp-req"), "lock-b"),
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

    let stale_err = node_a
        .execute(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("mp-req"), "stale-a"),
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
    Ok((has_lock, is_stale_fence_denied))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_3node_live_raft_quorum_failover_and_quorum_loss_refusal() -> TestResult<()> {
    let work = tempfile::TempDir::new().map_err(|e| e.to_string())?;
    let cluster = start_distinct_process_nodes(work.path()).await?;
    let pid_b = cluster.child_b.ready.pid;
    let pid_c = cluster.child_c.ready.pid;
    let term_3 = wait_for_node_leader(&cluster.node_a, std::time::Duration::from_secs(12)).await?;
    let timeout = std::time::Duration::from_secs(4);

    let (_, lock_a) = cluster
        .node_a
        .execute(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("mp-req"), "lock-a"),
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

    let lease_err = cluster
        .node_a
        .read(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("mp-read"), "lease-deny"),
            molten_raft_runtime::molten_raft_core::model::ReadMode::Lease,
            timeout,
        )
        .await;
    let is_lease_denied =
        matches!(lease_err, Err(molten_raft_runtime::CoordinationBackendError::LeaseReadDenied { .. }));
    assert!(is_lease_denied, "expected LeaseReadDenied, got {lease_err:?}");

    cluster.child_c.kill_abruptly()?;
    let (has_lock, is_stale_fence_denied) =
        verify_two_of_three_and_stale_fence(&cluster.node_a, fence_a, timeout).await?;

    cluster.child_b.kill_abruptly()?;
    let (is_no_quorum_write_refused, is_no_quorum_read_refused) =
        handoff::verify_quorum_loss_refusals(&cluster.node_a).await;
    cluster.node_a.shutdown().await;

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
            "two_of_three_linearizable_ok": has_lock,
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
