//! Leader-crash failover term advancement and local-only read-mode denial tests.

use super::super::support::*;

async fn wait_for_any_leader(
    nodes: &[Option<molten_raft_runtime::ReplicatedCoordinationBackend>],
    timeout: std::time::Duration,
) -> TestResult<(usize, u64)> {
    const POLL_MS: u64 = 25;
    let raw_polls = timeout.as_millis().checked_div(u128::from(POLL_MS)).ok_or("invalid zero poll interval")?;
    let max_polls = usize::try_from(raw_polls).map_err(|_| "poll count overflow".to_owned())?.saturating_add(64);
    debug_assert!(max_polls >= 64);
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
        Ok(Some(leader)) => {
            debug_assert!(leader.0 < nodes.len());
            Ok(leader)
        }
        Ok(None) | Err(_) => Err("timed out waiting for ready Raft leader".to_owned()),
    }
}

pub(super) async fn verify_quorum_loss_refusals(
    node_a: &molten_raft_runtime::ReplicatedCoordinationBackend,
) -> (bool, bool) {
    let short_timeout = std::time::Duration::from_millis(600);
    let write_no_quorum = node_a
        .execute(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("mp-req"), "no-quorum-write"),
            molten_raft_runtime::CoordinationCommand::AcquireLock {
                key: "k-lost".to_owned(),
                owner: "client-c".to_owned(),
                lease_ticks: 50,
                now_tick: 130,
            },
            short_timeout,
        )
        .await;
    let is_write_refused = matches!(
        write_no_quorum,
        Err(molten_raft_runtime::CoordinationBackendError::Runtime(
            molten_raft_runtime::NodeError::Timeout(_)
                | molten_raft_runtime::NodeError::QuorumUnavailable { .. }
                | molten_raft_runtime::NodeError::LeadershipLost { .. }
        ))
    );
    assert!(is_write_refused, "expected quorum-loss write refusal, got {write_no_quorum:?}");

    let read_no_quorum = node_a
        .read(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("mp-read"), "no-quorum-linear"),
            molten_raft_runtime::molten_raft_core::model::ReadMode::Linearizable,
            short_timeout,
        )
        .await;
    let is_read_refused = matches!(
        read_no_quorum,
        Err(molten_raft_runtime::CoordinationBackendError::Runtime(
            molten_raft_runtime::NodeError::Timeout(_)
                | molten_raft_runtime::NodeError::QuorumUnavailable { .. }
                | molten_raft_runtime::NodeError::LeadershipLost { .. }
        ))
    );
    assert!(is_read_refused, "expected quorum-loss linearizable read refusal, got {read_no_quorum:?}");
    (is_write_refused, is_read_refused)
}

async fn start_coord_member(
    name: &str,
    addr: std::net::SocketAddr,
    dir: &tempfile::TempDir,
    peers: &std::collections::BTreeMap<String, std::net::SocketAddr>,
    key: &molten_raft_runtime::ClusterKey,
) -> TestResult<molten_raft_runtime::ReplicatedCoordinationBackend> {
    molten_raft_runtime::ReplicatedCoordinationBackend::start(molten_raft_runtime::ConsensusNodeConfig {
        group_name: "c3-leader-failover".to_owned(),
        command_schema: "aspen.coordination.v1".to_owned(),
        node_id: name.to_owned(),
        listen_addr: addr,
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
    .map_err(|e| e.to_string())
}

async fn start_in_process_coord_group(
    dirs: &[tempfile::TempDir; 3],
) -> TestResult<Vec<Option<molten_raft_runtime::ReplicatedCoordinationBackend>>> {
    let key = molten_raft_runtime::ClusterKey::from_secret(&[0x71u8; 32]).map_err(|e| e.to_string())?;
    let addrs = [free_udp_addr()?, free_udp_addr()?, free_udp_addr()?];
    let names = ["lf-a", "lf-b", "lf-c"];
    let peers: std::collections::BTreeMap<String, _> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();
    let mut cluster = Vec::with_capacity(names.len());
    for ((name, addr), dir) in names.iter().zip(addrs.iter()).zip(dirs.iter()) {
        cluster.push(Some(start_coord_member(name, *addr, dir, &peers, &key).await?));
    }
    Ok(cluster)
}

async fn verify_post_failover_and_stale_job(
    new_leader: &molten_raft_runtime::ReplicatedCoordinationBackend,
    job_fence_a: molten_raft_runtime::coordination::WireFenceToken,
    timeout: std::time::Duration,
) -> TestResult<bool> {
    let post = new_leader
        .read(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("lf-read"), "post-failover"),
            molten_raft_runtime::molten_raft_core::model::ReadMode::Linearizable,
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(post.snapshot.jobs.get("dag-99").map(|j| j.owner_id.as_str()), Some("worker-a"));

    let _ = new_leader
        .execute(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("lf-req"), "exp"),
            molten_raft_runtime::CoordinationCommand::ExpireTick { now_tick: 70 },
            timeout,
        )
        .await
        .map_err(|e| e.to_string())?;
    let _ = new_leader
        .execute(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("lf-req"), "job-b"),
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
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("lf-req"), "stale-job-a"),
            molten_raft_runtime::CoordinationCommand::AdvanceJobStage {
                job_id: "dag-99".to_owned(),
                owner_id: "worker-a".to_owned(),
                fence: job_fence_a,
                stage_ref: molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("stage"), "stale"),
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
    Ok(is_stale_job_denied)
}

fn assert_local_only_read_denials() -> (bool, bool) {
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
    (is_local_linear_denied, is_local_lease_denied)
}

async fn claim_initial_job_fence(
    leader: &molten_raft_runtime::ReplicatedCoordinationBackend,
    timeout: std::time::Duration,
) -> TestResult<molten_raft_runtime::coordination::WireFenceToken> {
    let (_, job_a) = leader
        .execute(
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("lf-req"), "job-a"),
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
    debug_assert!(!timeout.is_zero());
    match job_a {
        molten_raft_runtime::CoordinationOutcome::JobOwnershipClaimed(entry) => {
            debug_assert_eq!(entry.owner_id, "worker-a");
            Ok(entry.fence)
        }
        other => Err(format!("expected JobOwnershipClaimed, got {other:?}")),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_raft_leader_kill_failover_advances_term_and_denies_local_only_linearizable() -> TestResult<()> {
    let dirs = [
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
        tempfile::TempDir::new().map_err(|e| e.to_string())?,
    ];
    let mut group = start_in_process_coord_group(&dirs).await?;

    let (leader_idx, term_before) = wait_for_any_leader(&group, std::time::Duration::from_secs(10)).await?;
    let timeout = std::time::Duration::from_secs(5);
    let leader = group.get(leader_idx).and_then(Option::as_ref).ok_or("missing leader")?;
    let job_fence_a = claim_initial_job_fence(leader, timeout).await?;

    if let Some(slot) = group.get_mut(leader_idx)
        && let Some(dead) = slot.take()
    {
        dead.shutdown().await;
    }
    let (new_leader_idx, term_after) = wait_for_any_leader(&group, std::time::Duration::from_secs(10)).await?;
    assert_ne!(new_leader_idx, leader_idx);
    assert!(term_after > term_before, "failover leader term {term_after} must exceed {term_before}");

    let new_leader = group.get(new_leader_idx).and_then(Option::as_ref).ok_or("missing new leader")?;
    let is_stale_job_denied = verify_post_failover_and_stale_job(new_leader, job_fence_a, timeout).await?;
    let (is_local_linear_denied, is_local_lease_denied) = assert_local_only_read_denials();

    for slot in &mut group {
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
