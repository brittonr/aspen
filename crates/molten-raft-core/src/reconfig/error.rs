//! Deterministic refusal errors for Raft §4.1 dynamic membership reconfiguration.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Deterministic refusal reasons for Raft §4.1 dynamic membership reconfiguration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReconfigError {
    InvalidNodeId {
        node_id: super::types::NodeId,
        detail: &'static str,
    },
    InvalidConfigRef {
        detail: &'static str,
    },
    DuplicateConfigRef {
        config_ref: String,
    },
    InvalidMinimumVoters {
        min_safe_voters: u32,
        initial_voting_count: u32,
    },
    DuplicateInitialMember(super::types::NodeId),
    CurrentTermCommitRequired {
        term: u64,
        commit_index: u64,
    },
    PendingChangeInFlight {
        pending_index: u64,
        pending_term: u64,
    },
    LogIndexNotMonotonic {
        last_index: u64,
        proposed_index: u64,
    },
    NonMonotonicConfigEpoch {
        expected: u64,
        actual: u64,
    },
    AlreadyMember {
        node_id: super::types::NodeId,
        role: crate::model::MemberRole,
    },
    UnknownMember(super::types::NodeId),
    NotLearner {
        node_id: super::types::NodeId,
        role: crate::model::MemberRole,
    },
    NotVoter {
        node_id: super::types::NodeId,
        role: crate::model::MemberRole,
    },
    LearnerNotCaughtUp(super::types::NodeId),
    QuorumWouldDropBelowMinimum {
        current_voters: u32,
        min_voters: u32,
    },
    NoEligibleLeaderWouldRemain,
    VoterLimitExceeded {
        max_voters: u32,
    },
    LearnerLimitExceeded {
        max_learners: usize,
    },
    CommitIndexBeforePending {
        commit_index: u64,
        pending_index: u64,
    },
    ConfigPayloadMismatch {
        log_index: u64,
    },
    SnapshotBoundaryMismatch {
        detail: &'static str,
    },
    UnprovenCommittedRemoval {
        removed_voter: super::types::NodeId,
        required_quorum: u32,
        attestations: u32,
    },
    RemovedVoterStillPresent {
        removed_voter: super::types::NodeId,
    },
    EpochOverflow,
}

impl ReconfigError {
    fn fmt_membership_or_proof(&self, formatter: &mut core::fmt::Formatter<'_>) -> Option<core::fmt::Result> {
        Some(match self {
            Self::AlreadyMember { node_id, role } => {
                write!(formatter, "node `{node_id}` is already a member with role {}", role.as_str())
            }
            Self::UnknownMember(node_id) => write!(formatter, "node `{node_id}` is not a member of the group"),
            Self::NotLearner { node_id, role } => {
                write!(formatter, "cannot promote `{node_id}`: current role is {}, expected learner", role.as_str())
            }
            Self::NotVoter { node_id, role } => {
                write!(formatter, "cannot demote or remove voter `{node_id}`: current role is {}", role.as_str())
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
            } => {
                write!(formatter, "commit index {commit_index} has not reached pending config index {pending_index}")
            }
            Self::ConfigPayloadMismatch { log_index } => {
                write!(formatter, "config log entry at index {log_index} does not match expected MembershipConfig")
            }
            Self::SnapshotBoundaryMismatch { detail } => {
                write!(formatter, "dynamic Raft snapshot boundary mismatch: {detail}")
            }
            Self::UnprovenCommittedRemoval {
                removed_voter,
                required_quorum,
                attestations,
            } => write!(
                formatter,
                "cannot advance C_auth past removed voter `{removed_voter}` without quorum proof: got {attestations}/{required_quorum}"
            ),
            Self::RemovedVoterStillPresent { removed_voter } => {
                write!(formatter, "committed removal proof still lists `{removed_voter}` as a voter")
            }
            Self::EpochOverflow => formatter.write_str("dynamic membership config_epoch overflow"),
            _ => return None,
        })
    }
}

impl core::fmt::Display for ReconfigError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if let Some(result) = self.fmt_membership_or_proof(formatter) {
            return result;
        }
        match self {
            Self::InvalidNodeId { node_id, detail } => {
                write!(formatter, "invalid Raft member id `{node_id}`: {detail}")
            }
            Self::InvalidConfigRef { detail } => write!(formatter, "invalid dynamic Raft config_ref: {detail}"),
            Self::DuplicateConfigRef { config_ref } => {
                write!(formatter, "dynamic Raft config_ref `{config_ref}` must be distinct from the active config")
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
            Self::CurrentTermCommitRequired { term, commit_index } => write!(
                formatter,
                "leader in term {term} must commit a current-term entry before proposing a membership change (commit_index={commit_index})"
            ),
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
            Self::NonMonotonicConfigEpoch { expected, actual } => {
                write!(formatter, "expected config_epoch {expected}, got {actual}")
            }
            _ => Ok(()),
        }
    }
}

impl core::error::Error for ReconfigError {}
