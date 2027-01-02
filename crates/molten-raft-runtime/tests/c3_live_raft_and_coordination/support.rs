//! Shared receipt, UDP port helper, and Multi-Raft cluster builders for C3 live tests.

mod constants {
    pub type TestResult<T> = core::result::Result<T, String>;

    pub const RECEIPT_SCHEMA: &str = "molten-c3-live-raft-coord-receipt-v1";

    pub const NODE_A: &str = "node-a";
    pub const NODE_B: &str = "node-b";
    pub const NODE_C: &str = "node-c";
    pub const NODE_D: &str = "node-d";
    pub const NODE_E: &str = "node-e";
}

pub use self::constants::*;

#[derive(Debug, Clone, serde::Serialize)]
pub struct C3LiveReceipt {
    pub schema: &'static str,
    pub scenario: &'static str,
    pub initial_state: serde_json::Value,
    pub planted_fault: &'static str,
    pub observed_outcome: serde_json::Value,
    pub pass_predicate: &'static str,
    pub passed: bool,
}

pub fn record_and_verify_receipt(receipt: &C3LiveReceipt) -> TestResult<String> {
    if !receipt.passed {
        return Err(format!("receipt failed pass predicate for {}", receipt.scenario));
    }
    let encoded = serde_json::to_vec(receipt).map_err(|e| e.to_string())?;
    let receipt_ref = format!("blake3:{}", blake3::hash(&encoded).to_hex());
    if !receipt_ref.starts_with("blake3:") || receipt_ref.len() != 71 {
        return Err(format!("invalid canonical receipt ref: {receipt_ref}"));
    }
    let rendered = serde_json::to_string(receipt).map_err(|e| e.to_string())?;
    println!("c3_live_receipt scenario={} ref={receipt_ref} body={rendered}", receipt.scenario);
    Ok(receipt_ref)
}

pub fn free_udp_addr() -> TestResult<std::net::SocketAddr> {
    let sock =
        std::net::UdpSocket::bind(std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0))
            .map_err(|e| e.to_string())?;
    sock.local_addr().map_err(|e| e.to_string())
}

pub fn dynamic_config(
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
    node_id: &str,
    voters: &[&str],
    learners: &[&str],
) -> TestResult<molten_raft_runtime::GroupConfig> {
    let routing_key = molten_raft_runtime::molten_raft_core::multiraft::GroupRoutingKey::new(
        group_id,
        molten_raft_runtime::molten_raft_core::model::EngineProfile::Dynamic,
        1,
    )
    .map_err(|e| e.to_string())?;
    Ok(molten_raft_runtime::GroupConfig {
        routing_key,
        node_id: node_id.to_owned(),
        group_name: format!("dyn-{}", group_id.as_label()),
        command_schema: "test.c3.dynamic.v1".to_owned(),
        initial_voters: voters.iter().map(|s| (*s).to_owned()).collect(),
        initial_learners: learners.iter().map(|s| (*s).to_owned()).collect(),
        min_safe_voters: molten_raft_runtime::molten_raft_core::reconfig::DEFAULT_MIN_SAFE_VOTERS,
        snapshot_threshold: 128,
        fencing_epoch: 1,
    })
}

pub fn static_config(
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
    profile: molten_raft_runtime::molten_raft_core::model::EngineProfile,
    node_id: &str,
    voters: &[&str],
) -> TestResult<molten_raft_runtime::GroupConfig> {
    let routing_key = molten_raft_runtime::molten_raft_core::multiraft::GroupRoutingKey::new(group_id, profile, 1)
        .map_err(|e| e.to_string())?;
    Ok(molten_raft_runtime::GroupConfig {
        routing_key,
        node_id: node_id.to_owned(),
        group_name: format!("static-{}", group_id.as_label()),
        command_schema: "test.c3.static.v1".to_owned(),
        initial_voters: voters.iter().map(|s| (*s).to_owned()).collect(),
        initial_learners: std::collections::BTreeSet::new(),
        min_safe_voters: 3,
        snapshot_threshold: 128,
        fencing_epoch: 1,
    })
}

pub fn auth_for(
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
) -> molten_raft_runtime::ReconfigAuthorization {
    molten_raft_runtime::ReconfigAuthorization {
        actor_id: "operator-c3".to_owned(),
        capability_ref: molten_raft_runtime::labeled_ref(
            molten_raft_runtime::RefDomain("reconfig-cap"),
            &group_id.as_label(),
        ),
        authorized_group_id: group_id,
    }
}

pub fn build_dynamic_cluster(
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
    voters: &[&str],
) -> TestResult<std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>> {
    voters
        .iter()
        .map(|&node| {
            let mut host = molten_raft_runtime::GroupClusterManager::new(
                molten_raft_runtime::GroupRedbStore::in_memory().map_err(|e| e.to_string())?,
            );
            let cfg = dynamic_config(group_id, node, voters, &[])?;
            let _ = host.register_group(cfg).map_err(|e| e.to_string())?;
            Ok((node.to_owned(), host))
        })
        .collect()
}

fn deliver_one_frame(
    hosts: &mut std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>,
    frame: molten_raft_runtime::ScopedWireFrame,
    queue: &mut std::collections::VecDeque<molten_raft_runtime::ScopedWireFrame>,
) -> TestResult<()> {
    let target = frame.envelope.to.clone();
    if let Some(host) = hosts.get_mut(&target) {
        let report = host.deliver_scoped_frame(frame).map_err(|e| e.to_string())?;
        queue.extend(report.outbound_frames);
    }
    Ok(())
}

pub fn deliver_all(
    hosts: &mut std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>,
    initial: Vec<molten_raft_runtime::ScopedWireFrame>,
) -> TestResult<()> {
    let mut queue: std::collections::VecDeque<molten_raft_runtime::ScopedWireFrame> = initial.into_iter().collect();
    let mut steps = 0usize;
    while let Some(frame) = queue.pop_front() {
        steps = steps.saturating_add(1);
        if steps > 2_000 {
            return Err("exceeded message delivery bound".to_owned());
        }
        deliver_one_frame(hosts, frame, &mut queue)?;
    }
    Ok(())
}

pub fn elect_leader(
    hosts: &mut std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>,
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
    leader_id: &str,
    commit_noop: bool,
) -> TestResult<()> {
    let timer_ref = hosts
        .get(leader_id)
        .and_then(|h| h.group_state(group_id))
        .ok_or_else(|| format!("missing host {leader_id}"))?
        .active_election_timer_ref
        .clone();
    let start = hosts
        .get_mut(leader_id)
        .ok_or_else(|| format!("missing host {leader_id}"))?
        .step_group(group_id, molten_raft_runtime::molten_raft_core::model::ReplicaEvent::ElectionTimeout { timer_ref })
        .map_err(|e| e.to_string())?;
    if commit_noop {
        deliver_all(hosts, start.outbound_frames)?;
        let hb = hosts
            .get_mut(leader_id)
            .ok_or_else(|| format!("missing host {leader_id}"))?
            .step_group(group_id, molten_raft_runtime::molten_raft_core::model::ReplicaEvent::HeartbeatTimeout)
            .map_err(|e| e.to_string())?;
        deliver_all(hosts, hb.outbound_frames)?;
    } else {
        let mut queue: std::collections::VecDeque<molten_raft_runtime::ScopedWireFrame> =
            start.outbound_frames.into_iter().collect();
        while let Some(frame) = queue.pop_front() {
            if matches!(
                frame.envelope.message,
                molten_raft_runtime::molten_raft_core::model::Message::AppendEntries { .. }
            ) {
                continue;
            }
            deliver_one_frame(hosts, frame, &mut queue)?;
        }
    }
    let role = hosts
        .get(leader_id)
        .and_then(|h| h.group_state(group_id))
        .ok_or_else(|| format!("missing host {leader_id}"))?
        .role;
    if role != molten_raft_runtime::molten_raft_core::model::ReplicaRole::Leader {
        return Err(format!("expected {leader_id} to be Leader, got {role:?}"));
    }
    debug_assert_eq!(role, molten_raft_runtime::molten_raft_core::model::ReplicaRole::Leader);
    debug_assert!(hosts.contains_key(leader_id));
    Ok(())
}
