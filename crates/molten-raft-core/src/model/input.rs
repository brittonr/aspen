//! What reaches a replica: peer protocol messages in their envelope, and local events.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaMessageEnvelope {
    pub group_binding_ref: String,
    pub service_generation: u64,
    pub from: String,
    pub to: String,
    pub message: Message,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReplicaEvent {
    ElectionTimeout {
        timer_ref: String,
    },
    HeartbeatTimeout,
    Message {
        envelope: ReplicaMessageEnvelope,
    },
    Propose {
        request_ref: String,
        command_ref: String,
        command_schema_ref: String,
    },
    Read {
        request_ref: String,
        mode: ReadMode,
    },
    CreateSnapshot {
        application_state_ref: String,
    },
    BeginDrain,
    Stop,
    /// At least the minimum election timeout has passed since this voter last heard from a current
    /// leader, before its own randomized election timer fired: the voter stops counting that
    /// leader as fresh when it judges a pre-vote. The live shell lets the election timer end
    /// contact; the fast-path simulation sends this event to model delayed leader messages.
    LeaderContactLapsed,
    /// Raft §3.10 leadership transfer: ask the current leader to hand leadership to `target_id`.
    /// When `target_id` is already caught up through `last_log_index`, the leader sends
    /// [`Message::TimeoutNow`]; otherwise it sends catch-up replication first.
    TransferLeadership {
        target_id: String,
    },
    /// Raft §4.1 dynamic single-server membership proposal (`live-raft-dynamic-v1` only).
    /// Denied fail-closed on static profiles, before a current-term commit, or while another
    /// configuration entry is uncommitted.
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    ProposeConfigChange {
        request_ref: String,
        change: crate::reconfig::ConfigChange,
        config_ref: String,
    },
    /// Peer protocol envelope for `live-raft-dynamic-v1` carrying verified configuration log
    /// entries or a snapshot configuration boundary alongside the canonical envelope.
    /// Denied fail-closed on static profiles as a substituted group binding.
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    DynamicMessage {
        envelope: ReplicaMessageEnvelope,
        config_entries: Vec<crate::reconfig::ConfigLogEntry>,
        snapshot_config: Option<Box<crate::reconfig::SnapshotConfigBoundary>>,
    },
    /// Advance a rebuilding dynamic member's authoritative committed configuration `C_auth` past a
    /// removed voter ONLY upon verified quorum or snapshot-boundary proof of committed removal.
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    AdvanceRebuildConfig {
        proof: Box<crate::reconfig::CommittedRemovalProof>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Message {
    RecoveryQuery {
        term: u64,
        requester_id: String,
        round_ref: String,
        from_index: u64,
        is_barrier: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    RecoveryReport {
        term: u64,
        peer_id: String,
        round_ref: String,
        observation_ref: String,
        from_index: u64,
        last_log_index: u64,
        commit_index: u64,
        entries: Vec<ReplicatedEntry>,
        snapshot: Option<Box<ReplicaSnapshot>>,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    RequestVote {
        term: u64,
        candidate_id: String,
        last_log_index: u64,
        last_log_term: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    VoteResponse {
        term: u64,
        voter_id: String,
        granted: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    /// A pre-candidate's question (Raft dissertation §9.6): would the recipient vote for it in
    /// `term`, the term after the pre-candidate's current one? Neither side adopts `term`.
    PreVote {
        term: u64,
        candidate_id: String,
        /// The pre-candidate's round; a response names it so a response to an earlier round is
        /// recognised as stale.
        round_ref: String,
        last_log_index: u64,
        last_log_term: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    /// The answer to [`Message::PreVote`]: `term` and `round_ref` echo the request.
    PreVoteResponse {
        term: u64,
        voter_id: String,
        round_ref: String,
        granted: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    AppendEntries {
        term: u64,
        leader_id: String,
        prev_log_index: u64,
        prev_log_term: u64,
        entries: Vec<ReplicatedEntry>,
        leader_commit: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    AppendResponse {
        term: u64,
        follower_id: String,
        success: bool,
        request_prev_log_index: u64,
        match_index: u64,
        conflict_index: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    ReadProbe {
        term: u64,
        leader_id: String,
        request_ref: String,
        required_index: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    ReadAcknowledgement {
        term: u64,
        follower_id: String,
        request_ref: String,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    InstallSnapshot {
        term: u64,
        leader_id: String,
        snapshot: Box<ReplicaSnapshot>,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    SnapshotResponse {
        term: u64,
        follower_id: String,
        snapshot_index: u64,
        accepted: bool,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    /// A leader's notice that the recipient acknowledged `acknowledged_index` (an entry of
    /// `acknowledged_term`) in `term` and now reports a shorter log: it lost acknowledged state.
    RebuildRequired {
        term: u64,
        leader_id: String,
        acknowledged_index: u64,
        acknowledged_term: u64,
        config_epoch: u64,
        fencing_epoch: u64,
    },
    /// Raft §3.10 `TimeoutNow`: sent by a leader to an up-to-date peer voter to trigger an
    /// immediate election campaign bypassing Pre-Vote (§9.6).
    TimeoutNow {
        term: u64,
        leader_id: String,
        config_epoch: u64,
        fencing_epoch: u64,
    },
}

impl Message {
    /// The message's term. For [`Message::PreVote`] and [`Message::PreVoteResponse`] it is the
    /// term a pre-candidate asks about, never a term any replica holds, so no replica adopts it.
    pub const fn term(&self) -> u64 {
        match self {
            Self::RequestVote { term, .. }
            | Self::RecoveryQuery { term, .. }
            | Self::RecoveryReport { term, .. }
            | Self::VoteResponse { term, .. }
            | Self::PreVote { term, .. }
            | Self::PreVoteResponse { term, .. }
            | Self::AppendEntries { term, .. }
            | Self::AppendResponse { term, .. }
            | Self::ReadProbe { term, .. }
            | Self::ReadAcknowledgement { term, .. }
            | Self::InstallSnapshot { term, .. }
            | Self::SnapshotResponse { term, .. }
            | Self::RebuildRequired { term, .. }
            | Self::TimeoutNow { term, .. } => *term,
        }
    }

    pub const fn config_epoch(&self) -> u64 {
        match self {
            Self::RequestVote { config_epoch, .. }
            | Self::RecoveryQuery { config_epoch, .. }
            | Self::RecoveryReport { config_epoch, .. }
            | Self::VoteResponse { config_epoch, .. }
            | Self::PreVote { config_epoch, .. }
            | Self::PreVoteResponse { config_epoch, .. }
            | Self::AppendEntries { config_epoch, .. }
            | Self::AppendResponse { config_epoch, .. }
            | Self::ReadProbe { config_epoch, .. }
            | Self::ReadAcknowledgement { config_epoch, .. }
            | Self::InstallSnapshot { config_epoch, .. }
            | Self::SnapshotResponse { config_epoch, .. }
            | Self::RebuildRequired { config_epoch, .. }
            | Self::TimeoutNow { config_epoch, .. } => *config_epoch,
        }
    }

    pub const fn fencing_epoch(&self) -> u64 {
        match self {
            Self::RequestVote { fencing_epoch, .. }
            | Self::RecoveryQuery { fencing_epoch, .. }
            | Self::RecoveryReport { fencing_epoch, .. }
            | Self::VoteResponse { fencing_epoch, .. }
            | Self::PreVote { fencing_epoch, .. }
            | Self::PreVoteResponse { fencing_epoch, .. }
            | Self::AppendEntries { fencing_epoch, .. }
            | Self::AppendResponse { fencing_epoch, .. }
            | Self::ReadProbe { fencing_epoch, .. }
            | Self::ReadAcknowledgement { fencing_epoch, .. }
            | Self::InstallSnapshot { fencing_epoch, .. }
            | Self::SnapshotResponse { fencing_epoch, .. }
            | Self::RebuildRequired { fencing_epoch, .. }
            | Self::TimeoutNow { fencing_epoch, .. } => *fencing_epoch,
        }
    }

    /// Whether the message belongs to a pre-vote round, whose term no recipient adopts.
    pub const fn is_pre_vote(&self) -> bool {
        matches!(self, Self::PreVote { .. } | Self::PreVoteResponse { .. })
    }
}
