//! One `molten-raft-core` step at one replica, its effects, and the fast-path consequences: a new
//! term pauses the acceptance log, leadership starts a coordinator, and commits reach the
//! application ledger and the recovery gate.

/// Apply `event` at `node` through the canonical kernel binding; a refused step changes
/// nothing.
pub(in super::super) fn raft_event(
    world: &mut super::super::model::cluster::FastPathWorld,
    node: usize,
    event: molten_raft_core::model::ReplicaEvent,
) {
    if !world.nodes[node].is_up || world.nodes[node].is_draining {
        return;
    }
    let transition = match crate::fabric_consistency::raft::apply_replica_event(&world.nodes[node].raft, event) {
        Ok(transition) => transition,
        Err(_) => return world.count("raft-step-refused"),
    };
    world.nodes[node].raft = transition.next;
    for effect in transition.effects {
        raft_effect(world, node, effect);
    }
    after_raft_transition(world, node);
}

fn raft_effect(
    world: &mut super::super::model::cluster::FastPathWorld,
    node: usize,
    effect: molten_raft_core::model::ReplicaEffect,
) {
    match effect {
        molten_raft_core::model::ReplicaEffect::Send { envelope } => match world.node_index(&envelope.to) {
            Some(to) => world.send(
                super::super::model::cluster::FrameRoute { from: node, to },
                super::super::model::wire::Payload::Raft(Box::new(envelope)),
            ),
            None => world.count("raft-send-unknown-peer"),
        },
        molten_raft_core::model::ReplicaEffect::ApplyCommitted { entries } => {
            for entry in &entries {
                super::recovery::apply_committed(world, node, entry);
            }
        }
        molten_raft_core::model::ReplicaEffect::ProposalOutcome {
            request_ref,
            disposition: molten_raft_core::model::ProposalDisposition::Committed,
            ..
        } => super::convergence::original_committed(world, node, &request_ref),
        molten_raft_core::model::ReplicaEffect::ProposalOutcome { .. }
        | molten_raft_core::model::ReplicaEffect::PersistHardState { .. }
        | molten_raft_core::model::ReplicaEffect::PersistRebuildMarker { .. }
        | molten_raft_core::model::ReplicaEffect::PersistEntries { .. }
        | molten_raft_core::model::ReplicaEffect::FlushLog { .. }
        | molten_raft_core::model::ReplicaEffect::PersistCommit { .. }
        | molten_raft_core::model::ReplicaEffect::PersistSnapshot { .. }
        | molten_raft_core::model::ReplicaEffect::ArmElectionTimer { .. }
        | molten_raft_core::model::ReplicaEffect::ArmHeartbeatTimer
        | molten_raft_core::model::ReplicaEffect::RestoreApplicationSnapshot { .. }
        | molten_raft_core::model::ReplicaEffect::ReadOutcome { .. }
        | molten_raft_core::model::ReplicaEffect::LifecycleChanged { .. } => {}
    }
}

/// Learn the term's leader, join a newer view, follow leadership, and try recovery.
pub(in super::super) fn after_raft_transition(world: &mut super::super::model::cluster::FastPathWorld, node: usize) {
    let raft = &world.nodes[node].raft;
    let is_leader = raft.role == molten_raft_core::model::ReplicaRole::Leader;
    let leader = raft.leader_id.as_deref().and_then(|leader| world.node_index(leader));
    let term = raft.current_term;
    if let Some(leader) = leader.or(is_leader.then_some(node)) {
        world.nodes[node].view_leaders.insert(term, leader);
    }
    if let Err(failure) = world.join_view(node) {
        world.count(&format!("join-view-refused:{failure}"));
    }
    world.sync_leadership(node);
    super::recovery::progress_catchup(world, node);
}
