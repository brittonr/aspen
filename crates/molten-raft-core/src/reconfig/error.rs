//! Deterministic refusal errors for Raft §4.1 dynamic membership reconfiguration.

use super::types::NodeId;
use crate::model::MemberRole;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Deterministic refusal reasons for Raft §4.1 dynamic membership reconfiguration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconfigError {
    InvalidNodeId {
        node_id: NodeId,
        detail: &'static str,
    },
    InvalidMinimumVoters {
        min_safe_voters: usize,
        initial_voting_count: usize,
    },
    DuplicateInitialMember(NodeId),
    PendingChangeInFlight {
        pending_index: u64,
        pending_term: u64,
    },
    LogIndexNotMonotonic {
        last_index: u64,
        proposed_index: u64,
    },
    AlreadyMember {
        node_id: NodeId,
        role: MemberRole,
    },
    UnknownMember(NodeId),
    NotALearner {
        node_id: NodeId,
        role: MemberRole,
    },
    NotAVoter {
        node_id: NodeId,
        role: MemberRole,
    },
    LearnerNotCaughtUp(NodeId),
    QuorumWouldDropBelowMinimum {
        current_voters: usize,
        min_voters: usize,
    },
    NoEligibleLeaderWouldRemain,
    VoterLimitExceeded {
        max_voters: usize,
    },
    LearnerLimitExceeded {
        max_learners: usize,
    },
    CommitIndexBeforePending {
        commit_index: u64,
        pending_index: u64,
    },
    EpochOverflow,
}

impl core::fmt::Display for ReconfigError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidNodeId { node_id, detail } => {
                write!(formatter, "invalid Raft member id `{node_id}`: {detail}")
            }
            Self::InvalidMinimumVoters {
                min_safe_voters,
                initial_voting_count,
            } => write!(
                formatter,
                "invalid min_safe_voters={min_safe_voters} for initial voting count {initial_voting_count}"
            ),
            Self::DuplicateInitialMember(node_id) => {
                write!(formatter, "duplicate member `{node_id}` in initial dynamic membership")
            }
            Self::PendingChangeInFlight {
                pending_index,
                pending_term,
            } => write!(
                formatter,
                "Raft §4.1 forbids overlapping config changes while change at index {pending_index} (term {pending_term}) is uncommitted"
            ),
            Self::LogIndexNotMonotonic {
                last_index,
                proposed_index,
            } => write!(
                formatter,
                "config change log index {proposed_index} must exceed previous config log index {last_index}"
            ),
            Self::AlreadyMember { node_id, role } => {
                write!(formatter, "node `{node_id}` is already a member with role {}", role.as_str())
            }
            Self::UnknownMember(node_id) => write!(formatter, "node `{node_id}` is not a member of the group"),
            Self::NotALearner { node_id, role } => {
                write!(formatter, "cannot promote `{node_id}`: current role is {}, expected learner", role.as_str())
            }
            Self::NotAVoter { node_id, role } => {
                write!(formatter, "cannot demote `{node_id}`: current role is {}, expected voter", role.as_str())
            }
            Self::LearnerNotCaughtUp(node_id) => {
                write!(formatter, "learner `{node_id}` is not caught up for voter promotion")
            }
            Self::QuorumWouldDropBelowMinimum {
                current_voters,
                min_voters,
            } => write!(
                formatter,
                "refusing membership shrink: voting count {current_voters} cannot drop below minimum safe count {min_voters}"
            ),
            Self::NoEligibleLeaderWouldRemain => {
                formatter.write_str("refusing membership change: at least one full voter eligible to lead must remain")
            }
            Self::VoterLimitExceeded { max_voters } => {
                write!(formatter, "voting member count would exceed maximum bound {max_voters}")
            }
            Self::LearnerLimitExceeded { max_learners } => {
                write!(formatter, "learner count would exceed maximum bound {max_learners}")
            }
            Self::CommitIndexBeforePending {
                commit_index,
                pending_index,
            } => write!(formatter, "commit index {commit_index} has not reached pending config index {pending_index}"),
            Self::EpochOverflow => formatter.write_str("dynamic membership config_epoch overflow"),
        }
    }
}

impl core::error::Error for ReconfigError {}
