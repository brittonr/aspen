//! One five-voter replica process: its listener and durable root, the scripted fresh phase that
//! node A leads, and the restart phase in which every voter rejoins and node A leads again.

use super::*;

type Node = crate::fabric_consistency::raft::live_cluster::Node;

const SECRET_BYTES: [u8; FIVE_STATIC_VOTERS] = [53, 59, 61, 67, 71];
/// Idle polls a leader waits after a proposal that cannot reach a quorum.
const STALL_POLLS: usize = 30;
/// Every this many steps a restarted node retries recovery or, as leader, sends a heartbeat.
const RETRY_STEPS: usize = 10;
/// Steps node A waits after a restarted campaign before it campaigns again.
const CAMPAIGN_RETRY_STEPS: usize = 50;
const NODE_LOOP_LIMIT: usize = 3_000;

pub(super) async fn run(
    node_id: String,
    run_directory: std::path::PathBuf,
    mode: ChildMode,
) -> crate::failures::Result<()> {
    let position = VOTERS
        .iter()
        .position(|voter| *voter == node_id)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("five-voter child is outside static membership"))?;
    let peers = crate::fabric_transport::cross_process::tests::admitted_test_peers(&VOTERS);
    let listener =
        crate::fabric_transport::cross_process::tests::listener_admitting(SECRET_BYTES[position], peers).await?;
    write_value(&endpoint_path(&run_directory, &node_id), &listener.handoff().value)?;
    for voter in VOTERS {
        wait_for_file(&endpoint_path(&run_directory, voter))?;
    }
    let endpoints = VOTERS
        .iter()
        .map(|voter| {
            let value = read_value(&endpoint_path(&run_directory, voter))?;
            Ok(((*voter).to_owned(), crate::fabric_transport::parse_endpoint(&value)?))
        })
        .collect::<crate::failures::Result<std::collections::BTreeMap<_, _>>>()?;
    let group = super::super::super::tests::five_voter_group();
    let root = durability_path(&run_directory, &node_id);
    std::fs::create_dir_all(&root).map_err(crate::failures::Failure::from)?;
    let setup = crate::fabric_consistency::raft::live_cluster::setup::build_node_at_root;
    let recover = crate::fabric_consistency::raft::live_cluster::setup::recover_node_at_root;
    let mut node = match mode {
        ChildMode::Fresh => setup(&group, &node_id, listener, &endpoints, &root).await?,
        ChildMode::Recover => recover(&group, &node_id, listener, &endpoints, &root).await?,
    };
    let listener = node
        .listener
        .take()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("five-voter listener is absent"))?;
    let mut ingress = ReplicaIngressPump::spawn(listener, ReplicaIngressConfig {
        session_ref: node.session_ref.clone(),
        accept_timeout: std::time::Duration::from_secs(CHILD_TIMEOUT_SECONDS),
        event_cap: INGRESS_EVENT_CAPACITY,
        delivery_cap: INGRESS_DELIVERY_LIMIT,
        delivery_window: INGRESS_DELIVERY_WINDOW,
    })?;
    write_signal(&run_directory.join(format!("{node_id}-ready.preserves")), "ready")?;
    debug_assert_eq!(endpoints.len(), FIVE_STATIC_VOTERS);
    debug_assert!(position < FIVE_STATIC_VOTERS);
    let is_leader = node_id == super::super::super::tests::NODE_A;
    match (mode, is_leader) {
        (ChildMode::Fresh, true) => lead_fresh(&mut node, &mut ingress, &run_directory).await?,
        (ChildMode::Fresh, false) => {
            pump_until(&mut node, &mut ingress, NODE_LOOP_LIMIT, |_| false).await.map(|_| ())?
        }
        (ChildMode::Recover, _) => rejoin(&mut node, &mut ingress, &run_directory, is_leader).await?,
    }
    node.listener = Some(ingress.shutdown().await?);
    crate::fabric_consistency::raft::live_cluster::setup::try_close_node(node).await.map(|_| ())
}

/// Handle ingress events until `is_done` holds or `max_polls` polls pass; returns whether it holds.
async fn pump_until(
    node: &mut Node,
    ingress: &mut ReplicaIngressPump,
    max_polls: usize,
    mut is_done: impl FnMut(&Node) -> bool,
) -> crate::failures::Result<bool> {
    for _poll in 0..max_polls {
        if is_done(node) {
            return Ok(true);
        }
        if let Some(event) = super::super::child::poll_event(ingress).await? {
            super::super::child::require_applied(node.service.handle_event(event.event).await)?;
        }
    }
    Ok(is_done(node))
}

async fn handle(node: &mut Node, event: ReplicaEvent) -> crate::failures::Result<()> {
    super::super::child::require_applied(node.service.handle_event(event).await)
}

fn proposal(label: &str) -> ReplicaEvent {
    ReplicaEvent::Propose {
        request_ref: super::super::super::tests::test_ref(label),
        command_ref: super::super::super::tests::test_ref(&format!("{label}-command")),
        command_schema_ref: super::super::super::tests::test_ref("live-cluster-command-schema"),
    }
}

fn is_applied(node: &Node, label: &str) -> bool {
    node.service.state().completed_requests.contains_key(&super::super::super::tests::test_ref(label))
}

/// Commit `label` through node A, or fail once the phase's polls are spent.
async fn commit(node: &mut Node, ingress: &mut ReplicaIngressPump, label: &str) -> crate::failures::Result<()> {
    handle(node, proposal(label)).await?;
    if pump_until(node, ingress, NODE_LOOP_LIMIT, |node| is_applied(node, label)).await? {
        return Ok(());
    }
    Err(crate::failures::Failure::invalid_harness(format!("five-voter leader never committed {label}")))
}

fn is_replicated_everywhere(node: &Node, index: u64) -> bool {
    let state = node.service.state();
    let acknowledged = state.match_index.iter().filter(|(peer, matched)| **peer != state.node_id && **matched >= index);
    acknowledged.count() + 1 == VOTERS.len()
}

async fn campaign(node: &mut Node) -> crate::failures::Result<()> {
    let timer_ref = node.service.state().active_election_timer_ref.clone();
    handle(node, ReplicaEvent::ElectionTimeout { timer_ref }).await
}

async fn lead_fresh(
    node: &mut Node,
    ingress: &mut ReplicaIngressPump,
    run_directory: &std::path::Path,
) -> crate::failures::Result<()> {
    wait_for_file(&run_directory.join(START_FILE))?;
    campaign(node).await?;
    if !pump_until(node, ingress, NODE_LOOP_LIMIT, |node| node.service.state().role == ReplicaRole::Leader).await? {
        return Err(crate::failures::Failure::invalid_harness("five-voter node A was never elected"));
    }
    commit(node, ingress, ALL_VOTERS_REQUEST).await?;
    // Every peer's acknowledgement is handled before any peer is crashed, so no crashed peer has a
    // connection to node A in flight and the commit covered every voter.
    if !pump_until(node, ingress, NODE_LOOP_LIMIT, |node| is_replicated_everywhere(node, REQUEST_INDEX)).await? {
        return Err(crate::failures::Failure::invalid_harness("five-voter peers never all acknowledged"));
    }
    debug_assert_eq!(node.service.state().role, ReplicaRole::Leader);
    debug_assert!(is_applied(node, ALL_VOTERS_REQUEST));
    write_value(&run_directory.join(COMMITTED_ALL_FILE), &participant_value(&participant(node)))?;
    wait_for_file(&run_directory.join(MINORITY_DOWN_FILE))?;
    commit(node, ingress, MAJORITY_REQUEST).await?;
    write_value(&run_directory.join(COMMITTED_MAJORITY_FILE), &participant_value(&participant(node)))?;
    wait_for_file(&run_directory.join(MAJORITY_DOWN_FILE))?;
    handle(node, proposal(NO_QUORUM_REQUEST)).await?;
    pump_until(node, ingress, STALL_POLLS, |_| false).await?;
    handle(node, ReplicaEvent::HeartbeatTimeout).await?;
    pump_until(node, ingress, STALL_POLLS, |_| false).await?;
    write_value(&run_directory.join(STALLED_FILE), &participant_value(&participant(node)))?;
    pump_until(node, ingress, NODE_LOOP_LIMIT, |_| false).await.map(|_| ())
}

/// Rejoin after the crash: retry recovery until every voter is reconciled, then node A campaigns
/// and commits the restart request; every node reports once it has applied it.
async fn rejoin(
    node: &mut Node,
    ingress: &mut ReplicaIngressPump,
    run_directory: &std::path::Path,
    is_leader: bool,
) -> crate::failures::Result<()> {
    let node_id = node.service.state().node_id.clone();
    wait_for_file(&run_directory.join(RESTART_START_FILE))?;
    let mut campaign_step = None;
    let mut is_proposed = false;
    let mut is_reported = false;
    for step in 0..NODE_LOOP_LIMIT {
        if run_directory.join(STOP_FILE).is_file() {
            if node.service.state().rejoin != ReplicaRejoin::Voter {
                return Err(crate::failures::Failure::invalid_harness(
                    "restarted voter never regained voting admission",
                ));
            }
            debug_assert_eq!(node.service.state().rejoin, ReplicaRejoin::Voter);
            debug_assert!(!node_id.is_empty());
            return Ok(());
        }
        let is_recovering = matches!(node.service.state().rejoin, ReplicaRejoin::Recovering(_));
        if is_recovering && step.is_multiple_of(RETRY_STEPS) {
            campaign(node).await?;
        }
        let reconciled = run_directory.join(format!("{node_id}-reconciled.preserves"));
        if !is_recovering && !reconciled.is_file() {
            write_signal(&reconciled, "reconciled")?;
        }
        let is_all_reconciled =
            VOTERS.iter().all(|voter| run_directory.join(format!("{voter}-reconciled.preserves")).is_file());
        let is_campaign_due = campaign_step.is_none_or(|started| step >= started + CAMPAIGN_RETRY_STEPS);
        let should_campaign = is_leader && is_all_reconciled && node.service.state().role != ReplicaRole::Leader;
        if should_campaign && is_campaign_due {
            campaign(node).await?;
            campaign_step = Some(step);
        }
        let is_leading = node.service.state().role == ReplicaRole::Leader;
        if is_leading && !is_proposed {
            handle(node, proposal(RESTART_REQUEST)).await?;
            is_proposed = true;
        }
        let is_restart_applied = is_applied(node, RESTART_REQUEST);
        if is_restart_applied && !is_reported {
            write_value(&caught_up_path(run_directory, &node_id), &participant_value(&participant(node)))?;
            is_reported = true;
        }
        if is_leading && is_restart_applied && step.is_multiple_of(RETRY_STEPS) {
            handle(node, ReplicaEvent::HeartbeatTimeout).await?;
        }
        if let Some(event) = super::super::child::poll_event(ingress).await? {
            handle(node, event.event).await?;
        }
    }
    Err(crate::failures::Failure::invalid_harness(
        "restarted five-voter replica exhausted its bounded event loop",
    ))
}
