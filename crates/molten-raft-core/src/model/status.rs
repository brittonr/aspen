//! The replica's complete deterministic state between steps.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReplicaRead {
    pub request_ref: String,
    pub term: u64,
    pub required_index: u64,
    pub acknowledgements: alloc::collections::BTreeSet<String>,
}

/// A leader's record of which voters acknowledged its term, counted in its own heartbeats: the
/// logical clock a leader has. Leader-volatile, like `next_index` and `match_index`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuorumContact {
    /// The term this record belongs to; a record of any other term is no contact.
    pub term: u64,
    /// Heartbeat timeouts the leader has taken in `term`.
    pub heartbeats: u64,
    /// For each peer, the value of `heartbeats` when its latest current-term acknowledgement (a
    /// granted vote, an append, read or snapshot response) arrived.
    pub acknowledged: alloc::collections::BTreeMap<String, u64>,
}

/// A pre-candidate's open pre-vote round (Raft dissertation §9.6). Volatile: it never reaches
/// durable state, and a restart, any leader contact, any change of term, or the next election
/// timeout closes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreVoteRound {
    /// The term the round asks about: the pre-candidate's current term plus one.
    pub term: u64,
    /// The election timer ref armed when the round opened; responses echo it.
    pub round_ref: String,
    /// The voters that granted, the pre-candidate included.
    pub grants: alloc::collections::BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReplicaRejoin {
    Voter,
    Recovering(RecoveryRound),
    VoteFenced {
        through_term: u64,
    },
    /// Rebuilding after the loss of every durable byte (`model::rebuild`); never votes or leads.
    Rebuilding(Rebuild),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryRound {
    pub round_ref: String,
    pub fence_term: Option<u64>,
    pub peers: alloc::collections::BTreeMap<String, RecoveryObservation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryObservation {
    pub observation_ref: String,
    pub current_term: u64,
    pub commit_index: u64,
    pub last_log_index: u64,
    pub entries: Vec<ReplicatedEntry>,
    pub snapshot: Option<Box<ReplicaSnapshot>>,
    pub is_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaState {
    pub profile: ReplicaProfile,
    pub engine_profile: RaftEngineProfile,
    pub node_id: String,
    pub membership: StaticMembership,
    pub dynamic_membership: Option<crate::reconfig::DynamicMembershipState>,
    pub member_role: MemberRole,
    pub learners: alloc::collections::BTreeMap<String, LearnerProgress>,
    pub role: ReplicaRole,
    pub lifecycle: ReplicaLifecycle,
    pub rejoin: ReplicaRejoin,
    pub current_term: u64,
    pub election_timer_sequence: u64,
    pub active_election_timer_ref: String,
    pub voted_for: Option<String>,
    pub leader_id: Option<String>,
    pub log: Vec<ReplicatedEntry>,
    pub commit_index: u64,
    pub last_applied: u64,
    pub snapshot: Option<ReplicaSnapshot>,
    pub completed_requests: alloc::collections::BTreeMap<String, u64>,
    pub pending_reads: alloc::collections::BTreeMap<String, PendingReplicaRead>,
    pub votes_received: alloc::collections::BTreeSet<String>,
    pub next_index: alloc::collections::BTreeMap<String, u64>,
    pub match_index: alloc::collections::BTreeMap<String, u64>,
    pub quorum_confirmed_term: Option<u64>,
    pub quorum_contact: Option<QuorumContact>,
    /// Whether this follower heard from the leader of its current term since its election timer
    /// last fired and no lapse was reported: leader stickiness denies pre-votes while it holds.
    pub is_leader_contact_fresh: bool,
    pub pre_vote: Option<PreVoteRound>,
}
