//! Telemetry snapshot projection for [`super::ConsensusNode`].

pub(super) struct TelemetryInput<'a> {
    pub(super) replica: &'a molten_raft_core::model::ReplicaState,
    pub(super) local_addr: std::net::SocketAddr,
    pub(super) preferred_leader: Option<&'a str>,
    pub(super) tick_ms: u64,
    pub(super) seeded: bool,
    pub(super) needs_genesis_snapshot: bool,
    pub(super) term_fence: Option<&'a super::TermFence>,
    pub(super) highest_fencing_token: u64,
    pub(super) applied_commits: u64,
    pub(super) snapshots_installed: u64,
    pub(super) transfers_sent: u64,
    pub(super) transfers_accepted: u64,
    pub(super) counters: &'a crate::network::TransportCounters,
    pub(super) isolated: &'a std::sync::atomic::AtomicBool,
    pub(super) last_error: Option<String>,
}

fn replica_role_lifecycle_and_quorum(
    replica: &molten_raft_core::model::ReplicaState,
) -> (&'static str, &'static str, u64, bool) {
    let role = match replica.role {
        molten_raft_core::model::ReplicaRole::Leader => "leader",
        molten_raft_core::model::ReplicaRole::Follower => "follower",
        molten_raft_core::model::ReplicaRole::Candidate => "candidate",
    };
    let lifecycle = match replica.lifecycle {
        molten_raft_core::model::ReplicaLifecycle::Running => "running",
        molten_raft_core::model::ReplicaLifecycle::Draining => "draining",
        molten_raft_core::model::ReplicaLifecycle::Stopped => "stopped",
    };
    let last_log_index = replica
        .log
        .last()
        .map(|entry| entry.index)
        .or_else(|| replica.snapshot.as_ref().map(|s| s.last_included_index))
        .unwrap_or(0);
    let has_quorum = match replica.role {
        molten_raft_core::model::ReplicaRole::Leader => !molten_raft_core::transition::is_cut_off_leader(replica),
        molten_raft_core::model::ReplicaRole::Follower => {
            replica.leader_id.is_some() && replica.is_leader_contact_fresh
        }
        molten_raft_core::model::ReplicaRole::Candidate => false,
    };
    debug_assert!(!role.is_empty() && !lifecycle.is_empty());
    debug_assert!(replica.role != molten_raft_core::model::ReplicaRole::Candidate || !has_quorum);
    (role, lifecycle, last_log_index, has_quorum)
}

pub(super) fn build_telemetry(input: &TelemetryInput<'_>) -> super::NodeTelemetry {
    let replica = input.replica;
    let (role, lifecycle, last_log_index, has_quorum) = replica_role_lifecycle_and_quorum(replica);
    let active_fence = input.term_fence.filter(|f| f.term == replica.current_term);
    let is_leader_ready = replica.role == molten_raft_core::model::ReplicaRole::Leader
        && input.seeded
        && !input.needs_genesis_snapshot
        && has_quorum
        && replica.quorum_confirmed_term == Some(replica.current_term)
        && active_fence.is_some();
    debug_assert!(active_fence.is_none_or(|f| f.term == replica.current_term));
    debug_assert!(!is_leader_ready || replica.role == molten_raft_core::model::ReplicaRole::Leader);

    super::NodeTelemetry {
        node_id: replica.node_id.clone(),
        listen: input.local_addr.to_string(),
        voters: replica.membership.voters.clone(),
        peer_count: replica.membership.voters.len().saturating_sub(1),
        quorum_members: (replica.membership.voters.len() / 2).saturating_add(1),
        role: role.to_owned(),
        lifecycle: lifecycle.to_owned(),
        term: replica.current_term,
        leader_id: replica.leader_id.clone(),
        preferred_leader: input.preferred_leader.map(str::to_owned),
        tick_ms: input.tick_ms,
        commit_index: replica.commit_index,
        last_log_index,
        has_quorum,
        leader_ready: is_leader_ready,
        seeded: input.seeded,
        fencing_token: active_fence.map(|f| f.token),
        term_start_index: active_fence.map(|f| f.term_start_index),
        term_start_entry_ref: active_fence.map(|f| f.commit_receipt_ref.clone()),
        highest_fencing_token: input.highest_fencing_token,
        applied_commits: input.applied_commits,
        snapshots_installed: input.snapshots_installed,
        pre_vote_active: replica.pre_vote.is_some(),
        rebuilding: matches!(replica.rejoin, molten_raft_core::model::ReplicaRejoin::Rebuilding(_)),
        isolated: input.isolated.load(std::sync::atomic::Ordering::Acquire),
        peer_frames_received: input.counters.frames_received.load(std::sync::atomic::Ordering::Relaxed),
        peer_frames_rejected: input.counters.frames_rejected.load(std::sync::atomic::Ordering::Relaxed),
        peer_frames_dropped: input.counters.frames_dropped.load(std::sync::atomic::Ordering::Relaxed),
        frames_unauthenticated: input.counters.frames_unauthenticated.load(std::sync::atomic::Ordering::Relaxed),
        leadership_transfers_sent: input.transfers_sent,
        leadership_transfers_accepted: input.transfers_accepted,
        last_error: input.last_error.clone(),
    }
}
