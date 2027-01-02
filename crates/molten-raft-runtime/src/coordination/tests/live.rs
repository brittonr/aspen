//! Live 3-node replicated coordination failover, linearizable read, and stale-fence tests.

use crate::coordination::*;

async fn start_three_node_cluster()
-> Result<([tempfile::TempDir; 3], Vec<Option<ReplicatedCoordinationBackend>>), String> {
    let key = crate::ClusterKey::from_secret(&[0x53_u8; 32]).map_err(|err| err.to_string())?;
    let dirs = [
        tempfile::TempDir::new().map_err(|err| err.to_string())?,
        tempfile::TempDir::new().map_err(|err| err.to_string())?,
        tempfile::TempDir::new().map_err(|err| err.to_string())?,
    ];
    let addrs = [
        super::free_udp_addr()?,
        super::free_udp_addr()?,
        super::free_udp_addr()?,
    ];
    let names = ["coord-a", "coord-b", "coord-c"];
    let peers: std::collections::BTreeMap<String, std::net::SocketAddr> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();

    let mut cluster: Vec<Option<ReplicatedCoordinationBackend>> = Vec::with_capacity(names.len());
    for ((name, addr), dir) in names.iter().zip(addrs.iter()).zip(dirs.iter()) {
        let cfg = crate::ConsensusNodeConfig {
            group_name: "test-replicated-coord".to_owned(),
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
            bootstrap_mode: crate::BootstrapMode::Immediate,
            rebuild_on_empty: false,
            relay_policy: crate::MeshRelayPolicy::Disabled,
        };
        let backend = ReplicatedCoordinationBackend::start(cfg).await.map_err(|err| err.to_string())?;
        assert_eq!(backend.execution_mode(), CoordinationExecutionMode::ReplicatedRaft);
        cluster.push(Some(backend));
    }
    assert_eq!(cluster.len(), names.len());
    Ok((dirs, cluster))
}

async fn seed_initial_coordination_state(
    leader: &ReplicatedCoordinationBackend,
    timeout: std::time::Duration,
) -> Result<(WireFenceToken, WireFenceToken), String> {
    let (_, lock_outcome) = leader
        .execute(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-req"), "lock-a"),
            CoordinationCommand::AcquireLock {
                key: "k".to_owned(),
                owner: "client-a".to_owned(),
                lease_ticks: 100,
                now_tick: 10,
            },
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;
    let client_a_fence = match lock_outcome {
        CoordinationOutcome::LockGranted { fence, .. } => fence,
        other => return Err(format!("expected LockGranted, got {other:?}")),
    };

    let (_, svc_outcome) = leader
        .execute(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-req"), "svc-a"),
            CoordinationCommand::RegisterService {
                service_id: "scheduler".to_owned(),
                instance_id: "inst-1".to_owned(),
                endpoint_ref: crate::naming::labeled_ref(crate::naming::RefDomain("endpoint"), "inst-1"),
                metadata: std::collections::BTreeMap::from([("zone".to_owned(), "us-west".to_owned())]),
                lease_ticks: 100,
                now_tick: 10,
            },
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;
    assert!(matches!(svc_outcome, CoordinationOutcome::ServiceRegistered(_)));

    let (_, job_outcome) = leader
        .execute(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-req"), "job-a"),
            CoordinationCommand::ClaimJobOwnership {
                job_id: "dag-42".to_owned(),
                owner_id: "worker-a".to_owned(),
                dag_epoch: 1,
                lease_ticks: 100,
                now_tick: 10,
            },
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;
    let job_a_fence = match job_outcome {
        CoordinationOutcome::JobOwnershipClaimed(entry) => entry.fence,
        other => return Err(format!("expected JobOwnershipClaimed, got {other:?}")),
    };

    // Planted negative: ReadMode::Lease MUST deny fail-closed on the leader.
    let lease_err = leader
        .read(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-read"), "lease-deny"),
            molten_raft_core::model::ReadMode::Lease,
            timeout,
        )
        .await;
    assert!(
        matches!(lease_err, Err(CoordinationBackendError::LeaseReadDenied { .. })),
        "expected LeaseReadDenied, got {lease_err:?}"
    );
    Ok((client_a_fence, job_a_fence))
}

async fn assert_post_failover_reads_and_contention(
    new_leader: &ReplicatedCoordinationBackend,
    client_a_fence: WireFenceToken,
    timeout: std::time::Duration,
) -> Result<(), String> {
    let linear_read = new_leader
        .read(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-read"), "post-failover"),
            molten_raft_core::model::ReadMode::Linearizable,
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;
    assert_eq!(linear_read.read_mode, "linearizable");
    assert_eq!(linear_read.execution_mode, CoordinationExecutionMode::ReplicatedRaft);
    let (holder, fence, expires) = linear_read.snapshot.locks.get("k").ok_or("lock k missing after failover")?;
    assert_eq!(holder, "client-a");
    assert_eq!(*fence, client_a_fence);
    assert_eq!(*expires, 110);
    assert!(linear_read.snapshot.services.contains_key("svc:scheduler:inst-1"));
    assert_eq!(linear_read.snapshot.jobs.get("dag-42").map(|j| j.owner_id.as_str()), Some("worker-a"));

    let stale_read = new_leader
        .read(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-read"), "local-stale"),
            molten_raft_core::model::ReadMode::LocalStale,
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;
    assert_eq!(stale_read.read_mode, "local-stale");

    let compete = new_leader
        .execute(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-req"), "lock-b-early"),
            CoordinationCommand::AcquireLock {
                key: "k".to_owned(),
                owner: "client-b".to_owned(),
                lease_ticks: 50,
                now_tick: 20,
            },
            timeout,
        )
        .await;
    assert!(
        matches!(compete, Err(CoordinationBackendError::Denied(CoordinationDenial::LockHeld { .. }))),
        "expected LockHeld, got {compete:?}"
    );
    Ok(())
}

async fn assert_stale_fences_rejected(
    new_leader: &ReplicatedCoordinationBackend,
    client_a_fence: WireFenceToken,
    job_a_fence: WireFenceToken,
    timeout: std::time::Duration,
) {
    let stale_lock_renew = new_leader
        .execute(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-req"), "stale-lock-a"),
            CoordinationCommand::RenewLock {
                key: "k".to_owned(),
                owner: "client-a".to_owned(),
                fence: client_a_fence,
                lease_ticks: 50,
                now_tick: 125,
            },
            timeout,
        )
        .await;
    assert!(
        matches!(stale_lock_renew, Err(CoordinationBackendError::Denied(CoordinationDenial::StaleFenceToken { .. }))),
        "expected StaleFenceToken on lock renew, got {stale_lock_renew:?}"
    );

    let stale_job_stage = new_leader
        .execute(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-req"), "stale-job-a"),
            CoordinationCommand::AdvanceJobStage {
                job_id: "dag-42".to_owned(),
                owner_id: "worker-a".to_owned(),
                fence: job_a_fence,
                stage_ref: crate::naming::labeled_ref(crate::naming::RefDomain("stage"), "stale"),
            },
            timeout,
        )
        .await;
    assert!(
        matches!(stale_job_stage, Err(CoordinationBackendError::Denied(CoordinationDenial::StaleFenceToken { .. }))),
        "expected StaleFenceToken on job stage advance, got {stale_job_stage:?}"
    );
}

async fn assert_expiry_and_stale_fence_rejection(
    new_leader: &ReplicatedCoordinationBackend,
    client_a_fence: WireFenceToken,
    job_a_fence: WireFenceToken,
    timeout: std::time::Duration,
) -> Result<(), String> {
    let _ = new_leader
        .execute(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-req"), "expire-120"),
            CoordinationCommand::ExpireTick { now_tick: 120 },
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;
    let (_, lock_b) = new_leader
        .execute(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-req"), "lock-b-ok"),
            CoordinationCommand::AcquireLock {
                key: "k".to_owned(),
                owner: "client-b".to_owned(),
                lease_ticks: 50,
                now_tick: 120,
            },
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;
    let client_b_fence = match lock_b {
        CoordinationOutcome::LockGranted { fence, .. } => fence,
        other => return Err(format!("expected LockGranted for B, got {other:?}")),
    };
    assert!(client_b_fence > client_a_fence, "new term fence must strictly exceed stale fence");

    let _ = new_leader
        .execute(
            crate::naming::labeled_ref(crate::naming::RefDomain("coord-req"), "job-b-ok"),
            CoordinationCommand::ClaimJobOwnership {
                job_id: "dag-42".to_owned(),
                owner_id: "worker-b".to_owned(),
                dag_epoch: 2,
                lease_ticks: 50,
                now_tick: 120,
            },
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;

    assert_stale_fences_rejected(new_leader, client_a_fence, job_a_fence, timeout).await;
    assert_eq!(new_leader.execution_mode(), CoordinationExecutionMode::ReplicatedRaft);
    Ok(())
}

// r[verify molten.coordination.replicated_raft_backend]
#[tokio::test]
async fn replicated_coordination_survives_leader_kill_enforces_linearizable_reads_denies_lease_and_stale_fence()
-> Result<(), String> {
    let (_dirs, mut cluster) = start_three_node_cluster().await?;
    let leader_idx = super::wait_for_ready_leader(&cluster, std::time::Duration::from_secs(10)).await?;
    let timeout = std::time::Duration::from_secs(5);

    let leader = cluster.get(leader_idx).and_then(Option::as_ref).ok_or("missing leader")?;
    let (client_a_fence, job_a_fence) = seed_initial_coordination_state(leader, timeout).await?;

    if let Some(slot) = cluster.get_mut(leader_idx)
        && let Some(dead_leader) = slot.take()
    {
        dead_leader.shutdown().await;
    }
    let new_leader_idx = super::wait_for_ready_leader(&cluster, std::time::Duration::from_secs(10)).await?;
    assert_ne!(new_leader_idx, leader_idx);
    let new_leader = cluster.get(new_leader_idx).and_then(Option::as_ref).ok_or("missing new leader")?;

    assert_post_failover_reads_and_contention(new_leader, client_a_fence, timeout).await?;
    assert_expiry_and_stale_fence_rejection(new_leader, client_a_fence, job_a_fence, timeout).await?;

    for slot in &mut cluster {
        if let Some(node) = slot.take() {
            node.shutdown().await;
        }
    }
    Ok(())
}
