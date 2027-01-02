//! Executing a selected choice: deliveries, timers, submissions, storage completions, and faults.
//!
//! A crash loses every volatile field and every unflushed write; a restart rebuilds the Raft
//! follower and the acceptance log from durable state alone and republishes a pending report.

pub(in super::super) fn apply(
    world: &mut super::super::model::cluster::FastPathWorld,
    action: super::super::scheduler::choices::Action,
) -> crate::failures::Result<()> {
    match action {
        super::super::scheduler::choices::Action::Deliver(id) => deliver(world, id),
        super::super::scheduler::choices::Action::Drop(id) => {
            world.budget.drops = world.budget.drops.saturating_sub(1);
            world.frames.remove(&id);
            Ok(())
        }
        super::super::scheduler::choices::Action::Duplicate(id) => {
            world.budget.duplicates = world.budget.duplicates.saturating_sub(1);
            match world.frames.get(&id).cloned() {
                Some(frame) => dispatch(world, frame),
                None => Ok(()),
            }
        }
        super::super::scheduler::choices::Action::ElectionTimeout(node) => {
            spend_election_timeout(world);
            fire_election_timer(world, node);
            Ok(())
        }
        super::super::scheduler::choices::Action::Depose(node) => {
            spend_election_timeout(world);
            cut_off_every_leader(world);
            lapse_every_follower(world);
            fire_election_timer(world, node);
            complete_pre_vote_round(world, node)
        }
        super::super::scheduler::choices::Action::LapseLeaderContact(node) => {
            super::super::protocol::stepping::raft_event(
                world,
                node,
                molten_raft_core::model::ReplicaEvent::LeaderContactLapsed,
            );
            Ok(())
        }
        super::super::scheduler::choices::Action::Heartbeat(node) => {
            world.budget.heartbeats = world.budget.heartbeats.saturating_sub(1);
            super::super::protocol::stepping::raft_event(
                world,
                node,
                molten_raft_core::model::ReplicaEvent::HeartbeatTimeout,
            );
            Ok(())
        }
        super::super::scheduler::choices::Action::Submit(operation) => {
            world.submitted.insert(operation);
            for to in 0..world.nodes.len() {
                world.send(
                    super::super::model::cluster::FrameRoute {
                        from: super::super::model::wire::CLIENT,
                        to,
                    },
                    super::super::model::wire::Payload::Request(operation),
                );
            }
            Ok(())
        }
        super::super::scheduler::choices::Action::Persist(node) => {
            world.persist(node);
            Ok(())
        }
        super::super::scheduler::choices::Action::Acknowledge(node) => {
            world.acknowledge(node);
            Ok(())
        }
        super::super::scheduler::choices::Action::Flush(node) => {
            world.flush(node);
            Ok(())
        }
        fault => apply_fault(world, fault),
    }
}

fn apply_fault(
    world: &mut super::super::model::cluster::FastPathWorld,
    action: super::super::scheduler::choices::Action,
) -> crate::failures::Result<()> {
    match action {
        super::super::scheduler::choices::Action::Crash(node) => crash(world, node),
        super::super::scheduler::choices::Action::Restart(node) => return restart(world, node),
        super::super::scheduler::choices::Action::Isolate(node) => {
            world.budget.partitions = world.budget.partitions.saturating_sub(1);
            world.isolated = Some(node);
        }
        super::super::scheduler::choices::Action::Heal => world.isolated = None,
        super::super::scheduler::choices::Action::ExhaustStorage(node) => {
            world.budget.storage_exhaustions = world.budget.storage_exhaustions.saturating_sub(1);
            world.nodes[node].staged = None;
            world.count("storage-exhausted");
            world.advance_pipeline(node);
        }
        super::super::scheduler::choices::Action::Cancel(operation) => {
            world.budget.cancellations = world.budget.cancellations.saturating_sub(1);
            world.cancelled.insert(operation);
            world
                .frames
                .retain(|_, frame| frame.payload != super::super::model::wire::Payload::Request(operation));
            for node in &mut world.nodes {
                node.inbox.retain(|queued| *queued != operation);
            }
        }
        super::super::scheduler::choices::Action::Drain(node) => {
            world.budget.drains = world.budget.drains.saturating_sub(1);
            super::super::protocol::stepping::raft_event(
                world,
                node,
                molten_raft_core::model::ReplicaEvent::BeginDrain,
            );
            world.retire_coordinator(node);
            world.nodes[node].is_draining = true;
            world.nodes[node].inbox.clear();
            world.frames.retain(|_, frame| frame.to != node);
        }
        super::super::scheduler::choices::Action::Deliver(_)
        | super::super::scheduler::choices::Action::Drop(_)
        | super::super::scheduler::choices::Action::Duplicate(_)
        | super::super::scheduler::choices::Action::ElectionTimeout(_)
        | super::super::scheduler::choices::Action::Depose(_)
        | super::super::scheduler::choices::Action::LapseLeaderContact(_)
        | super::super::scheduler::choices::Action::Heartbeat(_)
        | super::super::scheduler::choices::Action::Submit(_)
        | super::super::scheduler::choices::Action::Persist(_)
        | super::super::scheduler::choices::Action::Acknowledge(_)
        | super::super::scheduler::choices::Action::Flush(_) => {}
    }
    debug_assert!(!world.nodes.is_empty());
    debug_assert!(world.isolated.is_none_or(|node| node < world.nodes.len()));
    Ok(())
}

/// A timer fired while something is in flight or someone leads spends the election budget.
fn spend_election_timeout(world: &mut super::super::model::cluster::FastPathWorld) {
    if !world.is_idle_and_leaderless() {
        world.budget.election_fires = world.budget.election_fires.saturating_sub(1);
    }
}

fn fire_election_timer(world: &mut super::super::model::cluster::FastPathWorld, node: usize) {
    let timer_ref = world.nodes[node].raft.active_election_timer_ref.clone();
    super::super::protocol::stepping::raft_event(world, node, molten_raft_core::model::ReplicaEvent::ElectionTimeout {
        timer_ref,
    });
}

/// Every active leader's heartbeat timer fires, through the kernel, until it has been cut off
/// from a quorum for one election timeout: no acknowledgement reaches it in that window. What
/// it sends meanwhile stays in flight, delayed past the window, for the scheduler to
/// deliver, drop or duplicate later.
fn cut_off_every_leader(world: &mut super::super::model::cluster::FastPathWorld) {
    let leaders: Vec<usize> = (0..world.nodes.len())
        .filter(|index| {
            let node = &world.nodes[*index];
            node.is_up && !node.is_draining && node.raft.role == molten_raft_core::model::ReplicaRole::Leader
        })
        .collect();
    for leader in leaders {
        let window = molten_raft_core::transition::acknowledgement_window(&world.nodes[leader].raft.profile);
        debug_assert!(leader < world.nodes.len());
        debug_assert!(window > 0);
        for _ in 0..=window {
            if crate::fabric_consistency::raft::is_cut_off_leader(&world.nodes[leader].raft) {
                break;
            }
            super::super::protocol::stepping::raft_event(
                world,
                leader,
                molten_raft_core::model::ReplicaEvent::HeartbeatTimeout,
            );
        }
    }
}

/// Every active follower that still holds its leader contact loses it.
fn lapse_every_follower(world: &mut super::super::model::cluster::FastPathWorld) {
    let holding: Vec<usize> = (0..world.nodes.len())
        .filter(|index| {
            let node = &world.nodes[*index];
            let is_follower = node.raft.role != molten_raft_core::model::ReplicaRole::Leader;
            node.is_up && !node.is_draining && is_follower && node.raft.is_leader_contact_fresh
        })
        .collect();
    for follower in holding {
        super::super::protocol::stepping::raft_event(
            world,
            follower,
            molten_raft_core::model::ReplicaEvent::LeaderContactLapsed,
        );
    }
}

/// The leader stays silent while `node`'s pre-vote round runs: every pre-vote `node` sent and
/// then every answer to it arrive, unless the partition holds them back. A quorum of grants
/// starts the real election, whose votes are delivered like any other frames.
fn complete_pre_vote_round(
    world: &mut super::super::model::cluster::FastPathWorld,
    node: usize,
) -> crate::failures::Result<()> {
    deliver_every(world, |frame| frame.from == node && is_pre_vote(frame))?;
    deliver_every(world, |frame| frame.to == node && is_pre_vote_answer(frame))
}

/// Deliver every frame in flight that `selects` picks and the partition does not hold back.
fn deliver_every(
    world: &mut super::super::model::cluster::FastPathWorld,
    selects: impl Fn(&super::super::model::wire::Frame) -> bool,
) -> crate::failures::Result<()> {
    let ids: Vec<u64> = world
        .frames
        .iter()
        .filter(|(_, frame)| selects(frame) && !world.is_partitioned(frame))
        .map(|(id, _)| *id)
        .collect();
    for id in ids {
        deliver(world, id)?;
    }
    Ok(())
}

fn deliver(world: &mut super::super::model::cluster::FastPathWorld, id: u64) -> crate::failures::Result<()> {
    match world.frames.remove(&id) {
        Some(frame) => dispatch(world, frame),
        None => Ok(()),
    }
}

fn dispatch(
    world: &mut super::super::model::cluster::FastPathWorld,
    frame: super::super::model::wire::Frame,
) -> crate::failures::Result<()> {
    let super::super::model::wire::Frame { from, to, payload } = frame;
    if !world.nodes[to].is_up || world.nodes[to].is_draining {
        return Ok(());
    }
    debug_assert!(to < world.nodes.len());
    debug_assert!(world.nodes[to].is_up);
    match payload {
        super::super::model::wire::Payload::Raft(envelope) => {
            super::super::protocol::stepping::raft_event(world, to, molten_raft_core::model::ReplicaEvent::Message {
                envelope: *envelope,
            })
        }
        super::super::model::wire::Payload::Request(operation) => {
            world.receive_request(to, super::super::model::cluster::OperationIndex(operation))
        }
        super::super::model::wire::Payload::Acknowledgement(acknowledgement) => {
            world.observe_acknowledgement(to, *acknowledgement)
        }
        super::super::model::wire::Payload::Report(report) => world.receive_report(to, *report),
        super::super::model::wire::Payload::Install { view, recovered } => {
            world.install_view(to, super::super::model::cluster::LeaderIndex(from), view, &recovered)
        }
    }
    Ok(())
}

fn crash(world: &mut super::super::model::cluster::FastPathWorld, node: usize) {
    world.budget.crashes = world.budget.crashes.saturating_sub(1);
    world.retire_coordinator(node);
    world.nodes[node].crash();
    world.frames.retain(|_, frame| frame.to != node);
}

fn restart(world: &mut super::super::model::cluster::FastPathWorld, node: usize) -> crate::failures::Result<()> {
    let raft = super::super::model::membership::restarted(&world.nodes[node].raft)?;
    let replica = &mut world.nodes[node];
    replica.raft = raft;
    replica.restore_log().map_err(super::super::protocol::replica::acceptance_failure)?;
    replica.is_up = true;
    replica.incarnation = replica.incarnation.saturating_add(1);
    if let Some(view) = replica.durable.paused_view {
        let report = molten_fastpath_core::acceleration::recover::RecoveryReport {
            replica_id: replica.id.clone(),
            base_view: view,
            accepted: replica.log.accepted(),
        };
        world.publish_report(node, report);
    }
    super::super::protocol::stepping::after_raft_transition(world, node);
    Ok(())
}

fn is_pre_vote(frame: &super::super::model::wire::Frame) -> bool {
    matches!(&frame.payload, super::super::model::wire::Payload::Raft(envelope)
        if matches!(envelope.message, molten_raft_core::model::Message::PreVote { .. }))
}

fn is_pre_vote_answer(frame: &super::super::model::wire::Frame) -> bool {
    matches!(&frame.payload, super::super::model::wire::Payload::Raft(envelope)
        if matches!(envelope.message, molten_raft_core::model::Message::PreVoteResponse { .. }))
}
