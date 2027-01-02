//! Positive and negative verification tests for scoped static profiles (`live-raft-static-v1` /
//! `live-raft-static-5-v1`), `live-raft-dynamic-v1` single-server §4.1 reconfiguration,
//! config-bound quorum rounds, snapshot+suffix membership reconstruction, disk-loss rebuild across
//! reconfiguration, and `(group_id, profile_id, generation)` Multi-Raft isolation.

mod diskloss;
mod epochs;
mod modes;
mod proofs;
mod reconfig;

use super::*;

pub(super) fn dynamic_config(
    epoch: u64,
    label: &str,
    voters: &[&str],
    learners: &[&str],
) -> crate::reconfig::MembershipConfig {
    crate::reconfig::MembershipConfig {
        config_epoch: epoch,
        config_ref: test_ref(label),
        voters: voters.iter().map(|id| (*id).to_owned()).collect(),
        witnesses: std::collections::BTreeSet::new(),
        learners: learners.iter().map(|id| (*id).to_owned()).collect(),
    }
}

pub(super) fn dynamic_node(node_id: &str, config: crate::reconfig::MembershipConfig) -> ReplicaState {
    crate::admission::initial_dynamic_state(
        node_id.to_owned(),
        config,
        crate::reconfig::DEFAULT_MIN_SAFE_VOTERS,
        profile(),
        &TestIdentity,
    )
    .expect("initial dynamic state")
}

/// Elect `leader_id` in a 3-voter dynamic group and return `(leader, followers)` BEFORE the
/// election no-op has committed (so `commit_index == 0`).
pub(super) fn elect_dynamic_uncommitted(voters: &[&str], leader_id: &str) -> (ReplicaState, Vec<ReplicaState>) {
    let config = dynamic_config(1, "dyn-cfg-1", voters, &[]);
    let mut nodes: Vec<ReplicaState> = voters.iter().map(|id| dynamic_node(id, config.clone())).collect();
    let leader_idx = nodes.iter().position(|n| n.node_id == leader_id).expect("leader index");

    let pre_round = apply_replica_event(&nodes[leader_idx], ReplicaEvent::ElectionTimeout {
        timer_ref: nodes[leader_idx].active_election_timer_ref.clone(),
    })
    .expect("pre-vote timeout");
    let mut cand = pre_round.next.clone();
    let mut campaign_step = None;
    for (peer_idx, peer) in nodes.iter_mut().enumerate() {
        if peer_idx == leader_idx {
            continue;
        }
        let req = sent_envelope_to(&pre_round, &peer.node_id);
        let ans = apply_replica_event(peer, ReplicaEvent::Message { envelope: req }).expect("pre-vote ans");
        *peer = ans.next.clone();
        let step = apply_replica_event(&cand, ReplicaEvent::Message {
            envelope: sent_envelope_to(&ans, leader_id),
        })
        .expect("pre-vote grant");
        cand = step.next.clone();
        if cand.role == ReplicaRole::Candidate {
            campaign_step = Some(step);
            break;
        }
    }
    let campaign = campaign_step.expect("candidate started campaign");
    let mut leader = campaign.next.clone();
    for (peer_idx, peer) in nodes.iter_mut().enumerate() {
        if peer_idx == leader_idx {
            continue;
        }
        let req = sent_envelope_to(&campaign, &peer.node_id);
        let ans = apply_replica_event(peer, ReplicaEvent::Message { envelope: req }).expect("vote ans");
        *peer = ans.next.clone();
        let step = apply_replica_event(&leader, ReplicaEvent::Message {
            envelope: sent_envelope_to(&ans, leader_id),
        })
        .expect("vote grant");
        leader = step.next;
        if leader.role == ReplicaRole::Leader {
            break;
        }
    }
    assert_eq!(leader.role, ReplicaRole::Leader);
    assert_eq!(leader.node_id, leader_id);
    let followers = nodes.into_iter().filter(|n| n.node_id != leader_id).collect();
    (leader, followers)
}

/// Commit the newly elected dynamic leader's current-term no-op through its followers.
pub(super) fn commit_dynamic_noop(
    mut leader: ReplicaState,
    mut followers: Vec<ReplicaState>,
) -> (ReplicaState, Vec<ReplicaState>) {
    let hb = apply_replica_event(&leader, ReplicaEvent::HeartbeatTimeout).expect("noop heartbeat");
    leader = hb.next.clone();
    for follower in &mut followers {
        let append = sent_envelope_to(&hb, &follower.node_id);
        let rep = apply_replica_event(follower, ReplicaEvent::Message { envelope: append }).expect("follower noop");
        *follower = rep.next.clone();
        let resp = sent_envelope_to(&rep, &leader.node_id);
        leader = apply_replica_event(&leader, ReplicaEvent::Message { envelope: resp })
            .expect("leader noop ack")
            .next;
    }
    (leader, followers)
}

/// Replicate a leader step's `AppendEntries` to `followers`, attaching any matching
/// `ConfigLogEntry` payloads from the leader's `dynamic_membership`, and deliver `AppendResponse`s
/// back to `leader`.
pub(super) fn replicate_dynamic_step(
    leader_step: &ReplicaTransition,
    mut followers: Vec<ReplicaState>,
) -> (ReplicaState, Vec<ReplicaState>) {
    let mut leader = leader_step.next.clone();
    let leader_cfg_log = leader.dynamic_membership.as_ref().expect("dynamic leader").config_log().clone();
    for follower in &mut followers {
        let Some(append) = leader_step.effects.iter().find_map(|eff| match eff {
            ReplicaEffect::Send { envelope } if envelope.to == follower.node_id => Some(envelope.clone()),
            ReplicaEffect::Send { .. }
            | ReplicaEffect::PersistHardState { .. }
            | ReplicaEffect::PersistRebuildMarker { .. }
            | ReplicaEffect::PersistEntries { .. }
            | ReplicaEffect::FlushLog { .. }
            | ReplicaEffect::PersistCommit { .. }
            | ReplicaEffect::PersistSnapshot { .. }
            | ReplicaEffect::ArmElectionTimer { .. }
            | ReplicaEffect::ArmHeartbeatTimer
            | ReplicaEffect::RestoreApplicationSnapshot { .. }
            | ReplicaEffect::ApplyCommitted { .. }
            | ReplicaEffect::ProposalOutcome { .. }
            | ReplicaEffect::ReadOutcome { .. }
            | ReplicaEffect::LifecycleChanged { .. } => None,
        }) else {
            continue;
        };
        let cfg_entries: Vec<crate::reconfig::ConfigLogEntry> = match &append.message {
            Message::AppendEntries { entries, .. } => entries
                .iter()
                .filter(|e| e.is_config_change())
                .filter_map(|e| leader_cfg_log.get(&e.index).cloned())
                .collect(),
            _ => Vec::new(),
        };
        let event = if cfg_entries.is_empty() {
            ReplicaEvent::Message { envelope: append }
        } else {
            ReplicaEvent::DynamicMessage {
                envelope: append,
                config_entries: cfg_entries,
                snapshot_config: None,
            }
        };
        let rep = apply_replica_event(follower, event).expect("follower replicate");
        *follower = rep.next.clone();
        let resp = sent_envelope_to(&rep, &leader.node_id);
        leader = apply_replica_event(&leader, ReplicaEvent::Message { envelope: resp }).expect("leader ack").next;
    }
    assert_eq!(leader.role, ReplicaRole::Leader);
    assert!(leader.dynamic_membership.is_some());
    (leader, followers)
}

#[derive(Clone, Copy)]
pub(super) struct ConfigLabels<'a> {
    pub(super) request: &'a str,
    pub(super) config: &'a str,
}

pub(super) fn propose_and_commit_config(
    leader: ReplicaState,
    followers: Vec<ReplicaState>,
    labels: ConfigLabels<'_>,
    change: crate::reconfig::ConfigChange,
) -> (ReplicaState, Vec<ReplicaState>) {
    let step = apply_replica_event(&leader, ReplicaEvent::ProposeConfigChange {
        request_ref: test_ref(labels.request),
        change,
        config_ref: test_ref(labels.config),
    })
    .expect("propose config change");
    let (leader, followers) = replicate_dynamic_step(&step, followers);
    // Propagate updated leader_commit to followers via heartbeat so followers also commit the config.
    let hb = apply_replica_event(&leader, ReplicaEvent::HeartbeatTimeout).expect("commit heartbeat");
    replicate_dynamic_step(&hb, followers)
}
