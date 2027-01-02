//! Multi-Raft dynamic reconfiguration, learner catch-up, and cross-group/mixed-profile
//! isolation tests.

mod guards;
mod isolation;
#[path = "reconfig.rs"]
mod membership;

pub(super) const NODE_A: &str = "node-a";
pub(super) const NODE_B: &str = "node-b";
pub(super) const NODE_C: &str = "node-c";
pub(super) const NODE_D: &str = "node-d";
pub(super) const NODE_E: &str = "node-e";

pub(super) fn dynamic_config(
    group_id: molten_raft_core::multiraft::ConsensusGroupId,
    node_id: &str,
    voters: &[&str],
    learners: &[&str],
) -> Result<super::GroupConfig, String> {
    let routing_key =
        molten_raft_core::multiraft::GroupRoutingKey::new(group_id, molten_raft_core::model::EngineProfile::Dynamic, 1)
            .map_err(|err| err.to_string())?;
    Ok(super::GroupConfig {
        routing_key,
        node_id: node_id.to_owned(),
        group_name: format!("dyn-{}", group_id.as_label()),
        command_schema: "test.dynamic.v1".to_owned(),
        initial_voters: voters.iter().map(|s| (*s).to_owned()).collect(),
        initial_learners: learners.iter().map(|s| (*s).to_owned()).collect(),
        min_safe_voters: molten_raft_core::reconfig::DEFAULT_MIN_SAFE_VOTERS,
        snapshot_threshold: 128,
        fencing_epoch: 1,
    })
}

pub(super) fn static_config(
    group_id: molten_raft_core::multiraft::ConsensusGroupId,
    profile: molten_raft_core::model::EngineProfile,
    node_id: &str,
    voters: &[&str],
) -> Result<super::GroupConfig, String> {
    let routing_key =
        molten_raft_core::multiraft::GroupRoutingKey::new(group_id, profile, 1).map_err(|err| err.to_string())?;
    Ok(super::GroupConfig {
        routing_key,
        node_id: node_id.to_owned(),
        group_name: format!("static-{}", group_id.as_label()),
        command_schema: "test.static.v1".to_owned(),
        initial_voters: voters.iter().map(|s| (*s).to_owned()).collect(),
        initial_learners: std::collections::BTreeSet::new(),
        min_safe_voters: 3,
        snapshot_threshold: 128,
        fencing_epoch: 1,
    })
}

pub(super) fn auth_for(group_id: molten_raft_core::multiraft::ConsensusGroupId) -> super::ReconfigAuthorization {
    super::ReconfigAuthorization {
        actor_id: "operator-alpha".to_owned(),
        capability_ref: crate::naming::labeled_ref(crate::naming::RefDomain("reconfig-cap"), &group_id.as_label()),
        authorized_group_id: group_id,
    }
}

/// Deliver all queued frames between hosts until quiescence (bounded to prevent loops).
pub(super) fn deliver_all(
    hosts: &mut std::collections::BTreeMap<String, super::GroupClusterManager>,
    initial: Vec<super::ScopedWireFrame>,
) -> Result<(), String> {
    let mut queue: std::collections::VecDeque<super::ScopedWireFrame> = initial.into_iter().collect();
    let mut steps = 0usize;
    while let Some(frame) = queue.pop_front() {
        steps = steps.saturating_add(1);
        if steps > 2_000 {
            return Err("exceeded message delivery bound".to_owned());
        }
        let target = frame.envelope.to.clone();
        if let Some(host) = hosts.get_mut(&target) {
            let report = host.deliver_scoped_frame(frame).map_err(|err| err.to_string())?;
            for outbound in report.outbound_frames {
                queue.push_back(outbound);
            }
        }
    }
    Ok(())
}

/// Elect `leader_id` on `group_id` via Pre-Vote + RequestVote; if `commit_noop` is true, also
/// replicates and commits the election no-op entry.
pub(super) fn elect_leader(
    hosts: &mut std::collections::BTreeMap<String, super::GroupClusterManager>,
    group_id: molten_raft_core::multiraft::ConsensusGroupId,
    leader_id: &str,
    commit_noop: bool,
) -> Result<(), String> {
    let timer_ref = hosts
        .get(leader_id)
        .and_then(|h| h.group_state(group_id))
        .ok_or_else(|| format!("missing host {leader_id}"))?
        .active_election_timer_ref
        .clone();
    let start = hosts
        .get_mut(leader_id)
        .ok_or_else(|| format!("missing host {leader_id}"))?
        .step_group(group_id, molten_raft_core::model::ReplicaEvent::ElectionTimeout { timer_ref })
        .map_err(|err| err.to_string())?;
    if commit_noop {
        deliver_all(hosts, start.outbound_frames)?;
        let hb = hosts
            .get_mut(leader_id)
            .ok_or_else(|| format!("missing host {leader_id}"))?
            .step_group(group_id, molten_raft_core::model::ReplicaEvent::HeartbeatTimeout)
            .map_err(|err| err.to_string())?;
        deliver_all(hosts, hb.outbound_frames)?;
    } else {
        // Complete PreVote + RequestVote only, stopping before replicating the election no-op.
        let mut queue: std::collections::VecDeque<super::ScopedWireFrame> = start.outbound_frames.into_iter().collect();
        while let Some(frame) = queue.pop_front() {
            if matches!(frame.envelope.message, molten_raft_core::model::Message::AppendEntries { .. }) {
                continue;
            }
            let target = frame.envelope.to.clone();
            if let Some(host) = hosts.get_mut(&target) {
                let report = host.deliver_scoped_frame(frame).map_err(|err| err.to_string())?;
                for outbound in report.outbound_frames {
                    queue.push_back(outbound);
                }
            }
        }
    }
    let role = hosts
        .get(leader_id)
        .and_then(|h| h.group_state(group_id))
        .ok_or_else(|| format!("missing host {leader_id}"))?
        .role;
    if role != molten_raft_core::model::ReplicaRole::Leader {
        return Err(format!("expected {leader_id} to be Leader, got {role:?}"));
    }
    debug_assert_eq!(role, molten_raft_core::model::ReplicaRole::Leader);
    debug_assert!(hosts.contains_key(leader_id));
    Ok(())
}

pub(super) fn build_dynamic_cluster(
    group_id: molten_raft_core::multiraft::ConsensusGroupId,
    voters: &[&str],
) -> Result<std::collections::BTreeMap<String, super::GroupClusterManager>, String> {
    voters
        .iter()
        .map(|&node| {
            let mut host = super::GroupClusterManager::new(
                crate::storage::GroupRedbStore::in_memory().map_err(|err| err.to_string())?,
            );
            let cfg = dynamic_config(group_id, node, voters, &[])?;
            let _ = host.register_group(cfg).map_err(|err| err.to_string())?;
            Ok((node.to_owned(), host))
        })
        .collect()
}
