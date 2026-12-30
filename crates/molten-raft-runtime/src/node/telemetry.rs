//! Telemetry snapshot projection for [`super::RaftNode`].

use std::net::SocketAddr;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use molten_raft_core::model::ReplicaLifecycle;
use molten_raft_core::model::ReplicaRejoin;
use molten_raft_core::model::ReplicaRole;
use molten_raft_core::model::ReplicaState;
use molten_raft_core::transition::is_cut_off_leader;

use super::RaftTelemetry;
use super::TermFence;
use crate::transport::TransportCounters;

pub(super) struct TelemetryInput<'a> {
    pub(super) replica: &'a ReplicaState,
    pub(super) local_addr: SocketAddr,
    pub(super) preferred_leader: Option<&'a str>,
    pub(super) tick_ms: u64,
    pub(super) seeded: bool,
    pub(super) needs_genesis_snapshot: bool,
    pub(super) term_fence: Option<&'a TermFence>,
    pub(super) highest_fencing_token: u64,
    pub(super) applied_commits: u64,
    pub(super) snapshots_installed: u64,
    pub(super) transfers_sent: u64,
    pub(super) transfers_accepted: u64,
    pub(super) counters: &'a TransportCounters,
    pub(super) isolated: &'a AtomicBool,
    pub(super) last_error: Option<String>,
}

pub(super) fn build_telemetry(input: &TelemetryInput<'_>) -> RaftTelemetry {
    let replica = input.replica;
    let local_addr = input.local_addr;
    let preferred_leader = input.preferred_leader;
    let tick_ms = input.tick_ms;
    let is_seeded = input.seeded;
    let needs_genesis_snapshot = input.needs_genesis_snapshot;
    let term_fence = input.term_fence;
    let highest_fencing_token = input.highest_fencing_token;
    let applied_commits = input.applied_commits;
    let snapshots_installed = input.snapshots_installed;
    let transfers_sent = input.transfers_sent;
    let transfers_accepted = input.transfers_accepted;
    let counters = input.counters;
    let isolated = input.isolated;
    let last_error = input.last_error.clone();
    let role = match replica.role {
        ReplicaRole::Leader => "leader",
        ReplicaRole::Follower => "follower",
        ReplicaRole::Candidate => "candidate",
    };
    let lifecycle = match replica.lifecycle {
        ReplicaLifecycle::Running => "running",
        ReplicaLifecycle::Draining => "draining",
        ReplicaLifecycle::Stopped => "stopped",
    };
    let last_log_index = replica
        .log
        .last()
        .map(|entry| entry.index)
        .or_else(|| replica.snapshot.as_ref().map(|s| s.last_included_index))
        .unwrap_or(0);
    let has_quorum = match replica.role {
        ReplicaRole::Leader => !is_cut_off_leader(replica),
        ReplicaRole::Follower => replica.leader_id.is_some() && replica.is_leader_contact_fresh,
        ReplicaRole::Candidate => false,
    };
    let active_fence = term_fence.filter(|f| f.term == replica.current_term);
    let is_leader_ready = replica.role == ReplicaRole::Leader
        && is_seeded
        && !needs_genesis_snapshot
        && has_quorum
        && replica.quorum_confirmed_term == Some(replica.current_term)
        && active_fence.is_some();

    RaftTelemetry {
        node_id: replica.node_id.clone(),
        listen: local_addr.to_string(),
        voters: replica.membership.voters.clone(),
        peer_count: replica.membership.voters.len().saturating_sub(1),
        quorum_size: (replica.membership.voters.len() / 2).saturating_add(1),
        role: role.to_owned(),
        lifecycle: lifecycle.to_owned(),
        term: replica.current_term,
        leader_id: replica.leader_id.clone(),
        preferred_leader: preferred_leader.map(str::to_owned),
        tick_ms,
        commit_index: replica.commit_index,
        last_log_index,
        has_quorum,
        leader_ready: is_leader_ready,
        seeded: is_seeded,
        fencing_token: active_fence.map(|f| f.token),
        term_start_index: active_fence.map(|f| f.term_start_index),
        term_start_entry_ref: active_fence.map(|f| f.commit_receipt_ref.clone()),
        highest_fencing_token,
        applied_commits,
        snapshots_installed,
        pre_vote_active: replica.pre_vote.is_some(),
        rebuilding: matches!(replica.rejoin, ReplicaRejoin::Rebuilding(_)),
        isolated: isolated.load(Ordering::Acquire),
        peer_frames_received: counters.frames_received.load(Ordering::Relaxed),
        peer_frames_rejected: counters.frames_rejected.load(Ordering::Relaxed),
        peer_frames_dropped: counters.frames_dropped.load(Ordering::Relaxed),
        frames_unauthenticated: counters.frames_unauthenticated.load(Ordering::Relaxed),
        leadership_transfers_sent: transfers_sent,
        leadership_transfers_accepted: transfers_accepted,
        last_error,
    }
}
