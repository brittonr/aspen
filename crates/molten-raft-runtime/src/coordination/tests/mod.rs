//! Positive and planted negative verification tests for [`super::ReplicatedCoordinationBackend`]
//! and [`super::LocalOnlyCoordinationBackend`].

mod live;

pub(super) fn free_udp_addr() -> Result<std::net::SocketAddr, String> {
    let sock =
        std::net::UdpSocket::bind(std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0))
            .map_err(|err| err.to_string())?;
    sock.local_addr().map_err(|err| err.to_string())
}

pub(super) async fn wait_for_ready_leader(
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
    let _ = machine.apply_committed(
        molten_raft_core::model::LogPosition { index: 1, term: 1 },
        super::CoordinationCommand::AcquireLock {
            key: "snap-k".to_owned(),
            owner: "owner-1".to_owned(),
            lease_ticks: 50,
            now_tick: 1,
        },
    );
    let _ = machine.apply_committed(
        molten_raft_core::model::LogPosition { index: 2, term: 1 },
        super::CoordinationCommand::ArriveBarrier {
            barrier_id: "b1".to_owned(),
            participant_id: "p1".to_owned(),
            required_participants: 1,
        },
    );
    let encoded = machine.encode_snapshot()?;
    let decoded = super::ReplicatedCoordinationMachine::decode_snapshot(&encoded)?;
    assert_eq!(machine, decoded);
    Ok(())
}
