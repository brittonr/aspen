//! Positive and planted negative verification tests for [`super::ReplicatedCoordinationBackend`]
//! and [`super::LocalOnlyCoordinationBackend`].

fn free_udp_addr() -> Result<std::net::SocketAddr, String> {
    let sock =
        std::net::UdpSocket::bind(std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0))
            .map_err(|err| err.to_string())?;
    sock.local_addr().map_err(|err| err.to_string())
}

async fn wait_for_ready_leader(
    nodes: &[Option<super::ReplicatedCoordinationBackend>],
    timeout: std::time::Duration,
) -> Result<usize, String> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        for (idx, maybe_node) in nodes.iter().enumerate() {
            if let Some(node) = maybe_node {
                let t = node.telemetry();
                if t.role == "leader" && t.leader_ready {
                    return Ok(idx);
                }
            }
        }
        if tokio::time::Instant::now() >= deadline {
            return Err("timed out waiting for ready coordination Raft leader".to_owned());
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
}

// r[verify molten.coordination.replicated_raft_backend]
#[tokio::test]
async fn replicated_coordination_survives_leader_kill_enforces_linearizable_reads_denies_lease_and_stale_fence()
-> Result<(), String> {
    let key = crate::ClusterKey::from_secret(&[0x53_u8; 32]).map_err(|err| err.to_string())?;
    let dirs = [
        tempfile::TempDir::new().map_err(|err| err.to_string())?,
        tempfile::TempDir::new().map_err(|err| err.to_string())?,
        tempfile::TempDir::new().map_err(|err| err.to_string())?,
    ];
    let addrs = [free_udp_addr()?, free_udp_addr()?, free_udp_addr()?];
    let names = ["coord-a", "coord-b", "coord-c"];
    let peers: std::collections::BTreeMap<String, std::net::SocketAddr> =
        names.iter().zip(addrs.iter()).map(|(name, addr)| ((*name).to_owned(), *addr)).collect();

    let mut cluster: Vec<Option<super::ReplicatedCoordinationBackend>> = Vec::with_capacity(names.len());
    for ((name, addr), dir) in names.iter().zip(addrs.iter()).zip(dirs.iter()) {
        let cfg = crate::RaftNodeConfig {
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
        let backend = super::ReplicatedCoordinationBackend::start(cfg).await.map_err(|err| err.to_string())?;
        assert_eq!(backend.execution_mode(), super::CoordinationExecutionMode::ReplicatedRaft);
        cluster.push(Some(backend));
    }

    let leader_idx = wait_for_ready_leader(&cluster, std::time::Duration::from_secs(10)).await?;
    let timeout = std::time::Duration::from_secs(5);

    // 1. Client A acquires a fenced lock/lease on key `k`, registers a service, and claims a job.
    let leader = cluster.get(leader_idx).and_then(Option::as_ref).ok_or("missing leader")?;
    let (_, lock_outcome) = leader
        .execute(
            crate::identity::labeled_ref("coord-req", "lock-a"),
            super::CoordinationCommand::AcquireLock {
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
        super::CoordinationOutcome::LockGranted { fence, .. } => fence,
        other => return Err(format!("expected LockGranted, got {other:?}")),
    };

    let (_, svc_outcome) = leader
        .execute(
            crate::identity::labeled_ref("coord-req", "svc-a"),
            super::CoordinationCommand::RegisterService {
                service_id: "scheduler".to_owned(),
                instance_id: "inst-1".to_owned(),
                endpoint_ref: crate::identity::labeled_ref("endpoint", "inst-1"),
                metadata: std::collections::BTreeMap::from([("zone".to_owned(), "us-west".to_owned())]),
                lease_ticks: 100,
                now_tick: 10,
            },
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;
    assert!(matches!(svc_outcome, super::CoordinationOutcome::ServiceRegistered(_)));

    let (_, job_outcome) = leader
        .execute(
            crate::identity::labeled_ref("coord-req", "job-a"),
            super::CoordinationCommand::ClaimJobOwnership {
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
        super::CoordinationOutcome::JobOwnershipClaimed(entry) => entry.fence,
        other => return Err(format!("expected JobOwnershipClaimed, got {other:?}")),
    };

    // Planted negative: ReadMode::Lease MUST deny fail-closed on the leader.
    let lease_err = leader
        .read(
            crate::identity::labeled_ref("coord-read", "lease-deny"),
            molten_raft_core::model::ReadMode::Lease,
            timeout,
        )
        .await;
    assert!(
        matches!(lease_err, Err(super::CoordinationBackendError::LeaseReadDenied { .. })),
        "expected LeaseReadDenied, got {lease_err:?}"
    );

    // 2. Kill the current leader and wait for failover to a new leader on the surviving 2 nodes.
    if let Some(slot) = cluster.get_mut(leader_idx)
        && let Some(dead_leader) = slot.take()
    {
        dead_leader.shutdown().await;
    }
    let new_leader_idx = wait_for_ready_leader(&cluster, std::time::Duration::from_secs(10)).await?;
    assert_ne!(new_leader_idx, leader_idx);
    let new_leader = cluster.get(new_leader_idx).and_then(Option::as_ref).ok_or("missing new leader")?;

    // 3. Client B issues ReadMode::Linearizable on the new leader and observes Client A's active fenced
    //    lease, service registration, and job ownership.
    let linear_read = new_leader
        .read(
            crate::identity::labeled_ref("coord-read", "post-failover"),
            molten_raft_core::model::ReadMode::Linearizable,
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;
    assert_eq!(linear_read.read_mode, "linearizable");
    assert_eq!(linear_read.execution_mode, super::CoordinationExecutionMode::ReplicatedRaft);
    let (holder, fence, expires) = linear_read.snapshot.locks.get("k").ok_or("lock k missing after failover")?;
    assert_eq!(holder, "client-a");
    assert_eq!(*fence, client_a_fence);
    assert_eq!(*expires, 110);
    assert!(linear_read.snapshot.services.contains_key("svc:scheduler:inst-1"));
    assert_eq!(linear_read.snapshot.jobs.get("dag-42").map(|j| j.owner_id.as_str()), Some("worker-a"));

    // ReadMode::LocalStale also succeeds cleanly.
    let stale_read = new_leader
        .read(
            crate::identity::labeled_ref("coord-read", "local-stale"),
            molten_raft_core::model::ReadMode::LocalStale,
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;
    assert_eq!(stale_read.read_mode, "local-stale");

    // 4. Competing lock acquire by Client B MUST be denied while Client A's lease is active.
    let compete = new_leader
        .execute(
            crate::identity::labeled_ref("coord-req", "lock-b-early"),
            super::CoordinationCommand::AcquireLock {
                key: "k".to_owned(),
                owner: "client-b".to_owned(),
                lease_ticks: 50,
                now_tick: 20,
            },
            timeout,
        )
        .await;
    assert!(
        matches!(compete, Err(super::CoordinationBackendError::Denied(super::CoordinationDenial::LockHeld { .. }))),
        "expected LockHeld, got {compete:?}"
    );

    // 5. Advance logical tick past expiry -> Client B acquires lock & job in the new term.
    let _ = new_leader
        .execute(
            crate::identity::labeled_ref("coord-req", "expire-120"),
            super::CoordinationCommand::ExpireTick { now_tick: 120 },
            timeout,
        )
        .await
        .map_err(|err| err.to_string())?;
    let (_, lock_b) = new_leader
        .execute(
            crate::identity::labeled_ref("coord-req", "lock-b-ok"),
            super::CoordinationCommand::AcquireLock {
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
        super::CoordinationOutcome::LockGranted { fence, .. } => fence,
        other => return Err(format!("expected LockGranted for B, got {other:?}")),
    };
    assert!(client_b_fence > client_a_fence, "new term fence must strictly exceed stale fence");

    let _ = new_leader
        .execute(
            crate::identity::labeled_ref("coord-req", "job-b-ok"),
            super::CoordinationCommand::ClaimJobOwnership {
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

    // 6. Planted negative: Client A's stale fence token from the prior term MUST be rejected
    //    deterministically on both lock and Job DAG operations.
    let stale_lock_renew = new_leader
        .execute(
            crate::identity::labeled_ref("coord-req", "stale-lock-a"),
            super::CoordinationCommand::RenewLock {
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
        matches!(
            stale_lock_renew,
            Err(super::CoordinationBackendError::Denied(super::CoordinationDenial::StaleFenceToken { .. }))
        ),
        "expected StaleFenceToken on lock renew, got {stale_lock_renew:?}"
    );

    let stale_job_stage = new_leader
        .execute(
            crate::identity::labeled_ref("coord-req", "stale-job-a"),
            super::CoordinationCommand::AdvanceJobStage {
                job_id: "dag-42".to_owned(),
                owner_id: "worker-a".to_owned(),
                fence: job_a_fence,
                stage_ref: crate::identity::labeled_ref("stage", "stale"),
            },
            timeout,
        )
        .await;
    assert!(
        matches!(
            stale_job_stage,
            Err(super::CoordinationBackendError::Denied(super::CoordinationDenial::StaleFenceToken { .. }))
        ),
        "expected StaleFenceToken on job stage advance, got {stale_job_stage:?}"
    );

    for slot in &mut cluster {
        if let Some(node) = slot.take() {
            node.shutdown().await;
        }
    }
    Ok(())
}

// r[verify molten.coordination.replicated_raft_backend]
#[test]
fn local_only_backend_denies_linearizable_and_lease_and_snapshot_roundtrips() -> Result<(), String> {
    let local = super::LocalOnlyCoordinationBackend::new();
    assert_eq!(local.execution_mode(), super::CoordinationExecutionMode::LocalOnlySingleProcess);

    let barrier = local
        .execute(super::CoordinationCommand::ArriveBarrier {
            barrier_id: "phase-2".to_owned(),
            participant_id: "worker-1".to_owned(),
            required_participants: 2,
        })
        .map_err(|err| err.to_string())?;
    assert!(matches!(barrier, super::CoordinationOutcome::BarrierUpdated {
        arrived_count: 1,
        released: false,
        ..
    }));

    // Local-only mode explicitly denies ReadMode::Linearizable and ReadMode::Lease fail-closed.
    assert!(matches!(
        local.read_with_raft_mode(molten_raft_core::model::ReadMode::Linearizable),
        Err(super::CoordinationBackendError::LinearizableDeniedInLocalOnlyMode { .. })
    ));
    assert!(matches!(
        local.read_with_raft_mode(molten_raft_core::model::ReadMode::Lease),
        Err(super::CoordinationBackendError::LeaseReadDenied { .. })
    ));

    let committed = local.read_local(super::LocalOnlyReadMode::LocalCommitted).map_err(|err| err.to_string())?;
    assert_eq!(committed.read_mode, "local-committed");
    assert_eq!(committed.execution_mode, super::CoordinationExecutionMode::LocalOnlySingleProcess);

    // Deterministic snapshot encode/decode roundtrip.
    let mut machine = super::ReplicatedCoordinationMachine::new();
    let _ = machine.apply_committed(1, 1, super::CoordinationCommand::AcquireLock {
        key: "snap-k".to_owned(),
        owner: "owner-1".to_owned(),
        lease_ticks: 50,
        now_tick: 1,
    });
    let _ = machine.apply_committed(2, 1, super::CoordinationCommand::ArriveBarrier {
        barrier_id: "b1".to_owned(),
        participant_id: "p1".to_owned(),
        required_participants: 1,
    });
    let encoded = machine.encode_snapshot()?;
    let decoded = super::ReplicatedCoordinationMachine::decode_snapshot(&encoded)?;
    assert_eq!(machine, decoded);
    Ok(())
}
