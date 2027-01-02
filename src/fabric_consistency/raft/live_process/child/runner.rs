use super::*;

pub(super) const NODE_A_SECRET_BYTE: u8 = 41;
pub(super) const NODE_B_SECRET_BYTE: u8 = 43;
pub(super) const NODE_C_SECRET_BYTE: u8 = 47;
pub(super) const EVENT_POLL_MILLISECONDS: u64 = 100;

pub(in super::super) async fn run(
    node_id: String,
    run_directory: std::path::PathBuf,
    mode: ChildMode,
) -> crate::failures::Result<()> {
    let listener = crate::fabric_transport::cross_process::tests::listener_with_secret(secret_byte(&node_id)?).await?;
    write_value(&endpoint_path(&run_directory, &node_id), &listener.handoff().value)?;
    wait_for_nodes(&run_directory, "endpoint")?;
    let endpoints = read_endpoints(&run_directory)?;
    let endpoint_identity = endpoints
        .get(&node_id)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("child endpoint identity is absent"))?
        .descriptor
        .public_endpoint_identity
        .clone();
    let group = super::super::super::tests::active_group();
    let durability_root = durability_path(&run_directory, &node_id);
    std::fs::create_dir_all(&durability_root).map_err(crate::failures::Failure::from)?;
    let node = match mode {
        ChildMode::Fresh => {
            crate::fabric_consistency::raft::live_cluster::setup::build_node_at_root(
                &group,
                &node_id,
                listener,
                &endpoints,
                &durability_root,
            )
            .await?
        }
        ChildMode::Recover => {
            crate::fabric_consistency::raft::live_cluster::setup::recover_node_at_root(
                &group,
                &node_id,
                listener,
                &endpoints,
                &durability_root,
            )
            .await?
        }
    };
    if mode == ChildMode::Recover {
        let phase = super::client_projection::SamplePhase("reopen");
        super::client_projection::sample(&run_directory, &node, &endpoint_identity, phase)?;
        return super::recovered::run(node_id, EndpointId(endpoint_identity), node, &run_directory).await;
    }
    run_fresh_node(node_id, EndpointId(endpoint_identity), node, &run_directory).await
}

pub(super) async fn run_fresh_node(
    node_id: String,
    endpoint_identity: EndpointId,
    mut node: crate::fabric_consistency::raft::live_cluster::Node,
    run_directory: &std::path::Path,
) -> crate::failures::Result<()> {
    let listener = node
        .listener
        .take()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("child live listener is absent"))?;
    let mut ingress = ReplicaIngressPump::spawn(listener, ReplicaIngressConfig {
        session_ref: node.session_ref.clone(),
        accept_timeout: std::time::Duration::from_secs(CHILD_TIMEOUT_SECONDS),
        event_cap: INGRESS_EVENT_CAPACITY,
        delivery_cap: INGRESS_DELIVERY_LIMIT,
        delivery_window: INGRESS_DELIVERY_WINDOW,
    })?;
    write_signal(&run_directory.join(format!("{node_id}-ready.preserves")), "ready")?;
    if node_id == super::super::super::tests::NODE_A {
        wait_for_file(&run_directory.join(START_FILE))?;
        run_leader(&mut node, &mut ingress, run_directory, &endpoint_identity.0).await?;
    } else {
        let is_c = node_id == super::super::super::tests::NODE_C;
        run_follower(&mut node, &mut ingress, run_directory, &endpoint_identity.0, is_c).await?;
    }
    node.listener = Some(ingress.shutdown().await?);
    finish_node(node_id, endpoint_identity, node, run_directory).await
}

pub(in super::super) async fn finish_node(
    node_id: String,
    endpoint_identity: EndpointId,
    node: crate::fabric_consistency::raft::live_cluster::Node,
    run_directory: &std::path::Path,
) -> crate::failures::Result<()> {
    let mut receipt = from_node(&node_id, EndpointIdRef(&endpoint_identity.0), &node)?;
    let phase = super::client_projection::SamplePhase("terminal");
    super::client_projection::sample(run_directory, &node, &endpoint_identity.0, phase)?;
    crate::fabric_consistency::raft::live_cluster::setup::close_node(node).await;
    receipt.clean_shutdown = true;
    write_value(&path(run_directory, &node_id), &value(&receipt))
}

pub(super) fn read_endpoints(
    run_directory: &std::path::Path,
) -> crate::failures::Result<std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>> {
    [
        super::super::super::tests::NODE_A,
        super::super::super::tests::NODE_B,
        super::super::super::tests::NODE_C,
    ]
    .into_iter()
    .map(|node_id| {
        let value = read_value(&endpoint_path(run_directory, node_id))?;
        Ok((node_id.to_string(), crate::fabric_transport::parse_endpoint(&value)?))
    })
    .collect()
}

pub(super) async fn run_leader(
    node: &mut crate::fabric_consistency::raft::live_cluster::Node,
    ingress: &mut ReplicaIngressPump,
    run_directory: &std::path::Path,
    endpoint_identity: &str,
) -> crate::failures::Result<()> {
    let timer_ref = node.service.state().active_election_timer_ref.clone();
    require_applied(node.service.handle_event(ReplicaEvent::ElectionTimeout { timer_ref }).await)?;
    let mut is_proposal_started = false;
    let mut is_read_started = false;
    let mut is_snapshot_started = false;
    let mut is_quorum_loss_started = false;
    for _step in 0..EVENT_LOOP_LIMIT {
        if run_directory.join(STOP_FILE).is_file() {
            return Ok(());
        }
        write_checkpoint_if_requested(run_directory, endpoint_identity, node)?;
        let Some(event) = poll_event(ingress).await? else {
            continue;
        };
        let outcome = node.service.handle_event(event.event).await;
        let is_read_completed = has_read_outcome(&outcome);
        require_applied(outcome)?;
        if node.service.state().role == ReplicaRole::Leader && !is_proposal_started {
            propose(node).await?;
            is_proposal_started = true;
        }
        if node.service.state().commit_index == REQUEST_INDEX && !is_read_started {
            super::client_projection::duplicate_if_requested(node, run_directory)?;
            begin_read(node).await?;
            is_read_started = true;
        }
        if is_read_completed && !is_snapshot_started {
            begin_snapshot_catch_up(node).await?;
            is_snapshot_started = true;
        }
        if is_snapshot_started
            && !is_quorum_loss_started
            && node.service.state().match_index.get(super::super::super::tests::NODE_C) == Some(&REQUEST_INDEX)
        {
            begin_quorum_loss(node, run_directory).await?;
            is_quorum_loss_started = true;
            write_signal(&run_directory.join(LEADER_DONE_FILE), "leader-done")?;
        }
    }
    Err(crate::failures::Failure::invalid_harness("leader exhausted its bounded event loop"))
}

pub(super) async fn propose(
    node: &mut crate::fabric_consistency::raft::live_cluster::Node,
) -> crate::failures::Result<()> {
    require_applied(
        node.service
            .handle_event(ReplicaEvent::Propose {
                request_ref: super::super::super::tests::test_ref(REQUEST_LABEL),
                command_ref: super::super::super::tests::test_ref("distinct-process-command"),
                command_schema_ref: super::super::super::tests::test_ref("live-cluster-command-schema"),
            })
            .await,
    )
}

pub(super) async fn begin_read(
    node: &mut crate::fabric_consistency::raft::live_cluster::Node,
) -> crate::failures::Result<()> {
    require_applied(
        node.service
            .handle_event(ReplicaEvent::Read {
                request_ref: super::super::super::tests::test_ref("distinct-process-read"),
                mode: crate::fabric_consistency::ReadMode::Linearizable,
            })
            .await,
    )
}

pub(super) async fn begin_quorum_loss(
    node: &mut crate::fabric_consistency::raft::live_cluster::Node,
    run_directory: &std::path::Path,
) -> crate::failures::Result<()> {
    write_signal(&run_directory.join(PARTITION_FILE), "partition")?;
    require_applied(
        node.service
            .handle_event(ReplicaEvent::Propose {
                request_ref: super::super::super::tests::test_ref(QUORUM_LOSS_REQUEST_LABEL),
                command_ref: super::super::super::tests::test_ref("distinct-process-quorum-loss-command"),
                command_schema_ref: super::super::super::tests::test_ref("live-cluster-command-schema"),
            })
            .await,
    )?;
    require_applied(
        node.service
            .handle_event(ReplicaEvent::Read {
                request_ref: super::super::super::tests::test_ref("distinct-process-quorum-loss-read"),
                mode: crate::fabric_consistency::ReadMode::Linearizable,
            })
            .await,
    )
}

pub(super) async fn begin_snapshot_catch_up(
    node: &mut crate::fabric_consistency::raft::live_cluster::Node,
) -> crate::failures::Result<()> {
    require_applied(
        node.service
            .handle_event(ReplicaEvent::CreateSnapshot {
                application_state_ref: super::super::super::tests::test_ref(APPLICATION_STATE_LABEL),
            })
            .await,
    )?;
    require_applied(node.service.handle_event(ReplicaEvent::HeartbeatTimeout).await)
}

pub(super) async fn run_follower(
    node: &mut crate::fabric_consistency::raft::live_cluster::Node,
    ingress: &mut ReplicaIngressPump,
    run_directory: &std::path::Path,
    endpoint_identity: &str,
    is_lag_until_snapshot: bool,
) -> crate::failures::Result<()> {
    let is_client = super::client_projection::input(run_directory)?.is_some();
    for _step in 0..EVENT_LOOP_LIMIT {
        if run_directory.join(STOP_FILE).is_file() {
            return Ok(());
        }
        write_checkpoint_if_requested(run_directory, endpoint_identity, node)?;
        let Some(event) = poll_event(ingress).await? else {
            continue;
        };
        if run_directory.join(PARTITION_FILE).is_file() {
            if is_client {
                write_signal(
                    &run_directory.join(format!("{}-client-fault-applied.preserves", node.service.state().node_id)),
                    "transport-event-dropped",
                )?;
            }
            continue;
        }
        if is_lag_until_snapshot && should_drop_before_snapshot(node.service.state(), &event.event) {
            continue;
        }
        require_applied(node.service.handle_event(event.event).await)?;
    }
    Err(crate::failures::Failure::invalid_harness("follower exhausted its bounded event loop"))
}

pub(super) fn should_drop_before_snapshot(state: &ReplicaState, event: &ReplicaEvent) -> bool {
    if state.snapshot.is_some() {
        return false;
    }
    matches!(event, ReplicaEvent::Message {
        envelope: ReplicaMessageEnvelope {
            message: Message::AppendEntries { entries, leader_commit, .. },
            ..
        }
    } if !entries.is_empty() || *leader_commit > INITIAL_COMMIT_INDEX)
        || matches!(event, ReplicaEvent::Message {
            envelope: ReplicaMessageEnvelope {
                message: Message::ReadProbe { .. },
                ..
            }
        })
}

pub(super) fn write_checkpoint_if_requested(
    run_directory: &std::path::Path,
    endpoint_identity: &str,
    node: &crate::fabric_consistency::raft::live_cluster::Node,
) -> crate::failures::Result<()> {
    let output = checkpoint_path(run_directory, &node.service.state().node_id);
    if !run_directory.join(CHECKPOINT_FILE).is_file() || output.is_file() {
        return Ok(());
    }
    let receipt = from_node(&node.service.state().node_id, EndpointIdRef(endpoint_identity), node)?;
    let phase = super::client_projection::SamplePhase("checkpoint");
    super::client_projection::sample(run_directory, node, endpoint_identity, phase)?;
    write_value(&output, &value(&receipt))
}
