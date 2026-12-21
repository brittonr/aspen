//! Raft §4.1 dynamic single-server membership reconfiguration.
//!
//! Pure `#![no_std]` + `alloc` state machine enforcing the single-uncommitted-configuration-change
//! invariant, minimum safe voting-quorum floors, non-voting learner catch-up tracking, rollback of
//! truncated uncommitted configuration entries, and zero-downtime voter handoff (for example,
//! migrating a voter seat from a laptop `aspen3` to an always-on host `aspen2` via
//! `AddLearner(aspen2)` → `PromoteVoter(aspen2)` → `DemoteToLearner(aspen3)` without ever losing
//! quorum intersection).

use alloc::collections::BTreeSet;

use crate::denial::refs::validate_identifier;
use crate::model::ClusterMemberConfig;
use crate::model::INITIAL_LOG_INDEX;
use crate::model::LearnerReplicationTracker;
use crate::model::MAX_STATIC_LEARNERS;
use crate::model::MemberRole;
use crate::model::majority_quorum;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Canonical cluster member identifier.
pub type NodeId = String;

/// Minimum absolute voting cohort size required by Raft safety (at least one full voter).
pub const ABSOLUTE_MIN_VOTERS: usize = 1;
/// Default high-availability minimum safe voting cohort size (3 voting members, quorum = 2).
pub const DEFAULT_MIN_SAFE_VOTERS: usize = 3;
/// Hard upper bound on voting members in a single dynamic consensus group.
pub const MAX_DYNAMIC_VOTERS: usize = 9;

/// Single-server membership transition (Raft dissertation §4.1).
///
/// Every transition adds or removes at most one voting server, ensuring that any strict majority
/// of `C_old` and any strict majority of `C_new` always intersect in at least one server.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConfigChange {
    /// Add a brand-new non-voting learner to catch up before voting promotion.
    AddLearner(NodeId),
    /// Promote an existing non-voting learner to a full voting member.
    PromoteVoter(NodeId),
    /// Demote an existing full voting member to a non-voting learner.
    DemoteToLearner(NodeId),
    /// Remove an existing member (voter, witness, or learner) from the group.
    RemoveMember(NodeId),
}

impl ConfigChange {
    /// The node identifier targeted by this configuration change.
    pub fn target_node(&self) -> &str {
        match self {
            Self::AddLearner(id) | Self::PromoteVoter(id) | Self::DemoteToLearner(id) | Self::RemoveMember(id) => {
                id.as_str()
            }
        }
    }

    /// Stable wire/log label for the configuration transition kind.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::AddLearner(_) => "add-learner",
            Self::PromoteVoter(_) => "promote-voter",
            Self::DemoteToLearner(_) => "demote-to-learner",
            Self::RemoveMember(_) => "remove-member",
        }
    }
}

/// An uncommitted configuration change currently appended to the Raft log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingConfigChange {
    pub log_index: u64,
    pub term: u64,
    pub change: ConfigChange,
}

/// Snapshot of a membership configuration at a commit boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipSnapshot {
    pub config_epoch: u64,
    pub voters: BTreeSet<NodeId>,
    pub witnesses: BTreeSet<NodeId>,
    pub learners: BTreeSet<NodeId>,
}

impl MembershipSnapshot {
    pub fn voting_count(&self) -> usize {
        self.voters.len().saturating_add(self.witnesses.len())
    }

    pub fn quorum_count(&self) -> usize {
        majority_quorum(self.voting_count())
    }

    pub fn voting_members(&self) -> BTreeSet<NodeId> {
        self.voters.union(&self.witnesses).cloned().collect()
    }
}

/// Summary returned when a single-server configuration transition is accepted into the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipTransition {
    pub pending: PendingConfigChange,
    pub previous_epoch: u64,
    pub new_epoch: u64,
    pub previous_quorum: usize,
    pub new_quorum: usize,
    pub previous_voting_count: usize,
    pub new_voting_count: usize,
}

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

/// Pure `#![no_std]` dynamic single-server Raft membership state machine (Raft §4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicMembershipState {
    config_epoch: u64,
    committed_config_epoch: u64,
    min_safe_voters: usize,
    require_learner_caught_up: bool,
    voters: BTreeSet<NodeId>,
    witnesses: BTreeSet<NodeId>,
    learners: BTreeSet<NodeId>,
    committed: MembershipSnapshot,
    pending: Option<PendingConfigChange>,
    last_config_log_index: u64,
    learner_tracker: LearnerReplicationTracker,
}

impl DynamicMembershipState {
    /// Construct a dynamic membership state with explicit `min_safe_voters` floor.
    pub fn new(
        voters: impl IntoIterator<Item = NodeId>,
        witnesses: impl IntoIterator<Item = NodeId>,
        learners: impl IntoIterator<Item = NodeId>,
        min_safe_voters: usize,
    ) -> Result<Self, ReconfigError> {
        let mut unique = BTreeSet::new();
        let mut voter_set = BTreeSet::new();
        for node_id in voters {
            check_node_id(&node_id)?;
            if !unique.insert(node_id.clone()) {
                return Err(ReconfigError::DuplicateInitialMember(node_id));
            }
            voter_set.insert(node_id);
        }
        let mut witness_set = BTreeSet::new();
        for node_id in witnesses {
            check_node_id(&node_id)?;
            if !unique.insert(node_id.clone()) {
                return Err(ReconfigError::DuplicateInitialMember(node_id));
            }
            witness_set.insert(node_id);
        }
        let mut learner_set = BTreeSet::new();
        for node_id in learners {
            check_node_id(&node_id)?;
            if !unique.insert(node_id.clone()) {
                return Err(ReconfigError::DuplicateInitialMember(node_id));
            }
            learner_set.insert(node_id);
        }

        if voter_set.is_empty() {
            return Err(ReconfigError::NoEligibleLeaderWouldRemain);
        }
        let voting_total = voter_set.len().saturating_add(witness_set.len());
        if min_safe_voters < ABSOLUTE_MIN_VOTERS || voting_total < min_safe_voters {
            return Err(ReconfigError::InvalidMinimumVoters {
                min_safe_voters,
                initial_voting_count: voting_total,
            });
        }
        if voting_total > MAX_DYNAMIC_VOTERS {
            return Err(ReconfigError::VoterLimitExceeded {
                max_voters: MAX_DYNAMIC_VOTERS,
            });
        }
        if learner_set.len() > MAX_STATIC_LEARNERS {
            return Err(ReconfigError::LearnerLimitExceeded {
                max_learners: MAX_STATIC_LEARNERS,
            });
        }

        let learner_vec: Vec<NodeId> = learner_set.iter().cloned().collect();
        let committed = MembershipSnapshot {
            config_epoch: 1,
            voters: voter_set.clone(),
            witnesses: witness_set.clone(),
            learners: learner_set.clone(),
        };
        Ok(Self {
            config_epoch: 1,
            committed_config_epoch: 1,
            min_safe_voters,
            require_learner_caught_up: false,
            voters: voter_set,
            witnesses: witness_set,
            learners: learner_set,
            committed,
            pending: None,
            last_config_log_index: 0,
            learner_tracker: LearnerReplicationTracker::new_for_learners(&learner_vec, INITIAL_LOG_INDEX),
        })
    }

    /// Construct a high-availability dynamic membership enforcing at least 3 voting members.
    pub fn new_ha(
        voters: impl IntoIterator<Item = NodeId>,
        witnesses: impl IntoIterator<Item = NodeId>,
        learners: impl IntoIterator<Item = NodeId>,
    ) -> Result<Self, ReconfigError> {
        Self::new(voters, witnesses, learners, DEFAULT_MIN_SAFE_VOTERS)
    }

    /// Enable or disable requiring a learner to be marked caught-up in
    /// [`LearnerReplicationTracker`] before [`ConfigChange::PromoteVoter`] is admitted.
    pub fn with_require_learner_caught_up(mut self, required: bool) -> Self {
        self.require_learner_caught_up = required;
        self
    }

    pub const fn config_epoch(&self) -> u64 {
        self.config_epoch
    }

    pub const fn committed_config_epoch(&self) -> u64 {
        self.committed_config_epoch
    }

    pub const fn min_safe_voters(&self) -> usize {
        self.min_safe_voters
    }

    pub fn voters(&self) -> &BTreeSet<NodeId> {
        &self.voters
    }

    pub fn witnesses(&self) -> &BTreeSet<NodeId> {
        &self.witnesses
    }

    pub fn learners(&self) -> &BTreeSet<NodeId> {
        &self.learners
    }

    pub fn committed_snapshot(&self) -> &MembershipSnapshot {
        &self.committed
    }

    pub fn pending(&self) -> Option<&PendingConfigChange> {
        self.pending.as_ref()
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn learner_tracker(&self) -> &LearnerReplicationTracker {
        &self.learner_tracker
    }

    pub fn learner_tracker_mut(&mut self) -> &mut LearnerReplicationTracker {
        &mut self.learner_tracker
    }

    /// Total voting members (`voters + witnesses`); learners never inflate quorum.
    pub fn voting_count(&self) -> usize {
        self.voters.len().saturating_add(self.witnesses.len())
    }

    /// Strict-majority quorum for the active configuration.
    pub fn quorum_count(&self) -> usize {
        majority_quorum(self.voting_count())
    }

    /// Sorted voting members (`voters` union `witnesses`).
    pub fn voting_members(&self) -> BTreeSet<NodeId> {
        self.voters.union(&self.witnesses).cloned().collect()
    }

    /// Lookup a node's active [`MemberRole`].
    pub fn role_of(&self, node_id: &str) -> Option<MemberRole> {
        if self.voters.contains(node_id) {
            Some(MemberRole::Voter)
        } else if self.witnesses.contains(node_id) {
            Some(MemberRole::Witness)
        } else if self.learners.contains(node_id) {
            Some(MemberRole::Learner)
        } else {
            None
        }
    }

    /// Verify the Raft §4.1 mathematical quorum-intersection invariant between the committed
    /// configuration `C_old` and the current configuration `C_new`:
    ///
    /// For single-server transitions, `|C_old ∩ C_new|` plus the two majorities satisfies:
    /// `quorum(C_old) + quorum(C_new) > |C_old ∪ C_new|`, so no two disjoint majorities can exist.
    pub fn quorum_intersects_committed(&self) -> bool {
        let old_voting = self.committed.voting_members();
        let new_voting = self.voting_members();
        let union_len = old_voting.union(&new_voting).count();
        self.committed.quorum_count().saturating_add(self.quorum_count()) > union_len
    }

    /// Propose a single-server Raft §4.1 configuration change at `(log_index, term)`.
    ///
    /// Per Raft §4.1, a server adopts the new configuration immediately upon appending it to the
    /// log, and rejects any subsequent configuration change until this entry is committed (or
    /// rolled back via [`Self::rollback_uncommitted`]).
    pub fn propose(
        &mut self,
        log_index: u64,
        term: u64,
        change: ConfigChange,
    ) -> Result<MembershipTransition, ReconfigError> {
        if let Some(in_flight) = &self.pending {
            return Err(ReconfigError::PendingChangeInFlight {
                pending_index: in_flight.log_index,
                pending_term: in_flight.term,
            });
        }
        if log_index == 0 || log_index <= self.last_config_log_index {
            return Err(ReconfigError::LogIndexNotMonotonic {
                last_index: self.last_config_log_index,
                proposed_index: log_index,
            });
        }
        check_node_id(change.target_node())?;
        let next_epoch = self.config_epoch.checked_add(1).ok_or(ReconfigError::EpochOverflow)?;

        let previous_epoch = self.config_epoch;
        let previous_voting_count = self.voting_count();
        let previous_quorum = self.quorum_count();

        self.validate_change(&change)?;
        self.apply_change_unchecked(&change, log_index);

        let pending = PendingConfigChange {
            log_index,
            term,
            change,
        };
        self.config_epoch = next_epoch;
        self.last_config_log_index = log_index;
        self.pending = Some(pending.clone());

        Ok(MembershipTransition {
            pending,
            previous_epoch,
            new_epoch: self.config_epoch,
            previous_quorum,
            new_quorum: self.quorum_count(),
            previous_voting_count,
            new_voting_count: self.voting_count(),
        })
    }

    /// Commit any pending configuration change whose `log_index <= commit_index`.
    ///
    /// Returns `Ok(Some(committed_change))` when a pending change commits, `Ok(None)` when no
    /// configuration change is pending, or `Err(CommitIndexBeforePending)` if `commit_index` has
    /// not yet reached the pending entry.
    pub fn commit(&mut self, commit_index: u64) -> Result<Option<PendingConfigChange>, ReconfigError> {
        let Some(in_flight) = self.pending.as_ref() else {
            return Ok(None);
        };
        if commit_index < in_flight.log_index {
            return Err(ReconfigError::CommitIndexBeforePending {
                commit_index,
                pending_index: in_flight.log_index,
            });
        }
        let committed_change = self.pending.take();
        self.committed_config_epoch = self.config_epoch;
        self.committed = MembershipSnapshot {
            config_epoch: self.config_epoch,
            voters: self.voters.clone(),
            witnesses: self.witnesses.clone(),
            learners: self.learners.clone(),
        };
        Ok(committed_change)
    }

    /// Roll back an uncommitted configuration entry if the Raft log is truncated to
    /// `truncated_to_index` (strictly below `pending.log_index`).
    ///
    /// Returns `true` if a pending configuration change was rolled back to the last committed
    /// snapshot, or `false` if nothing needed rollback.
    pub fn rollback_uncommitted(&mut self, truncated_to_index: u64) -> bool {
        let Some(in_flight) = self.pending.as_ref() else {
            return false;
        };
        if truncated_to_index >= in_flight.log_index {
            return false;
        }
        self.pending = None;
        self.config_epoch = self.committed.config_epoch;
        self.voters = self.committed.voters.clone();
        self.witnesses = self.committed.witnesses.clone();
        self.learners = self.committed.learners.clone();
        self.last_config_log_index = truncated_to_index;
        let learner_vec: Vec<NodeId> = self.learners.iter().cloned().collect();
        self.learner_tracker = LearnerReplicationTracker::new_for_learners(
            &learner_vec,
            truncated_to_index.saturating_add(1).max(INITIAL_LOG_INDEX),
        );
        true
    }

    /// Plan a zero-downtime single-server voter handoff from `from_voter` (e.g. laptop `aspen3`)
    /// to `to_node` (e.g. always-on host `aspen2`).
    ///
    /// Always expands quorum BEFORE shrinking:
    /// - If `to_node` is not yet a member: `[AddLearner(to), PromoteVoter(to),
    ///   DemoteToLearner(from)]`
    /// - If `to_node` is already a learner: `[PromoteVoter(to), DemoteToLearner(from)]`
    pub fn plan_voter_handoff(&self, from_voter: &str, to_node: &str) -> Result<Vec<ConfigChange>, ReconfigError> {
        check_node_id(from_voter)?;
        check_node_id(to_node)?;
        if from_voter == to_node {
            return Err(ReconfigError::AlreadyMember {
                node_id: to_node.to_owned(),
                role: MemberRole::Voter,
            });
        }
        match self.role_of(from_voter) {
            Some(MemberRole::Voter) => {}
            Some(role) => {
                return Err(ReconfigError::NotAVoter {
                    node_id: from_voter.to_owned(),
                    role,
                });
            }
            None => return Err(ReconfigError::UnknownMember(from_voter.to_owned())),
        }

        let mut plan = Vec::new();
        match self.role_of(to_node) {
            None => {
                if self.voting_count().saturating_add(1) > MAX_DYNAMIC_VOTERS {
                    return Err(ReconfigError::VoterLimitExceeded {
                        max_voters: MAX_DYNAMIC_VOTERS,
                    });
                }
                if self.learners.len().saturating_add(1) > MAX_STATIC_LEARNERS {
                    return Err(ReconfigError::LearnerLimitExceeded {
                        max_learners: MAX_STATIC_LEARNERS,
                    });
                }
                plan.push(ConfigChange::AddLearner(to_node.to_owned()));
                plan.push(ConfigChange::PromoteVoter(to_node.to_owned()));
                plan.push(ConfigChange::DemoteToLearner(from_voter.to_owned()));
            }
            Some(MemberRole::Learner) => {
                if self.voting_count().saturating_add(1) > MAX_DYNAMIC_VOTERS {
                    return Err(ReconfigError::VoterLimitExceeded {
                        max_voters: MAX_DYNAMIC_VOTERS,
                    });
                }
                plan.push(ConfigChange::PromoteVoter(to_node.to_owned()));
                plan.push(ConfigChange::DemoteToLearner(from_voter.to_owned()));
            }
            Some(role) => {
                return Err(ReconfigError::AlreadyMember {
                    node_id: to_node.to_owned(),
                    role,
                });
            }
        }
        Ok(plan)
    }

    /// Project the active dynamic membership into a [`ClusterMemberConfig`].
    pub fn to_cluster_member_config(&self, membership_ref: String) -> ClusterMemberConfig {
        ClusterMemberConfig {
            membership_ref,
            config_epoch: self.config_epoch,
            voters: self.voters.iter().cloned().collect(),
            witnesses: self.witnesses.iter().cloned().collect(),
            learners: self.learners.iter().cloned().collect(),
        }
    }

    fn validate_change(&self, change: &ConfigChange) -> Result<(), ReconfigError> {
        match change {
            ConfigChange::AddLearner(node_id) => {
                if let Some(role) = self.role_of(node_id) {
                    return Err(ReconfigError::AlreadyMember {
                        node_id: node_id.clone(),
                        role,
                    });
                }
                if self.learners.len() >= MAX_STATIC_LEARNERS {
                    return Err(ReconfigError::LearnerLimitExceeded {
                        max_learners: MAX_STATIC_LEARNERS,
                    });
                }
                Ok(())
            }
            ConfigChange::PromoteVoter(node_id) => match self.role_of(node_id) {
                None => Err(ReconfigError::UnknownMember(node_id.clone())),
                Some(MemberRole::Learner) => {
                    if self.require_learner_caught_up && !self.learner_tracker.is_caught_up(node_id) {
                        return Err(ReconfigError::LearnerNotCaughtUp(node_id.clone()));
                    }
                    if self.voting_count() >= MAX_DYNAMIC_VOTERS {
                        return Err(ReconfigError::VoterLimitExceeded {
                            max_voters: MAX_DYNAMIC_VOTERS,
                        });
                    }
                    Ok(())
                }
                Some(role) => Err(ReconfigError::NotALearner {
                    node_id: node_id.clone(),
                    role,
                }),
            },
            ConfigChange::DemoteToLearner(node_id) => match self.role_of(node_id) {
                None => Err(ReconfigError::UnknownMember(node_id.clone())),
                Some(MemberRole::Voter) => {
                    if self.voters.len() <= 1 {
                        return Err(ReconfigError::NoEligibleLeaderWouldRemain);
                    }
                    if self.voting_count().saturating_sub(1) < self.min_safe_voters {
                        return Err(ReconfigError::QuorumWouldDropBelowMinimum {
                            current_voters: self.voting_count(),
                            min_voters: self.min_safe_voters,
                        });
                    }
                    if self.learners.len() >= MAX_STATIC_LEARNERS {
                        return Err(ReconfigError::LearnerLimitExceeded {
                            max_learners: MAX_STATIC_LEARNERS,
                        });
                    }
                    Ok(())
                }
                Some(role) => Err(ReconfigError::NotAVoter {
                    node_id: node_id.clone(),
                    role,
                }),
            },
            ConfigChange::RemoveMember(node_id) => match self.role_of(node_id) {
                None => Err(ReconfigError::UnknownMember(node_id.clone())),
                Some(MemberRole::Learner) => Ok(()),
                Some(MemberRole::Voter) => {
                    if self.voters.len() <= 1 {
                        return Err(ReconfigError::NoEligibleLeaderWouldRemain);
                    }
                    if self.voting_count().saturating_sub(1) < self.min_safe_voters {
                        return Err(ReconfigError::QuorumWouldDropBelowMinimum {
                            current_voters: self.voting_count(),
                            min_voters: self.min_safe_voters,
                        });
                    }
                    Ok(())
                }
                Some(MemberRole::Witness) => {
                    if self.voting_count().saturating_sub(1) < self.min_safe_voters {
                        return Err(ReconfigError::QuorumWouldDropBelowMinimum {
                            current_voters: self.voting_count(),
                            min_voters: self.min_safe_voters,
                        });
                    }
                    Ok(())
                }
            },
        }
    }

    fn apply_change_unchecked(&mut self, change: &ConfigChange, log_index: u64) {
        match change {
            ConfigChange::AddLearner(node_id) => {
                self.learners.insert(node_id.clone());
                self.learner_tracker.progress.insert(node_id.clone(), crate::model::LearnerProgress {
                    next_index: log_index.saturating_add(1).max(INITIAL_LOG_INDEX),
                    match_index: 0,
                    caught_up: false,
                });
            }
            ConfigChange::PromoteVoter(node_id) => {
                self.learners.remove(node_id);
                self.learner_tracker.progress.remove(node_id);
                self.voters.insert(node_id.clone());
            }
            ConfigChange::DemoteToLearner(node_id) => {
                self.voters.remove(node_id);
                self.learners.insert(node_id.clone());
                self.learner_tracker.progress.insert(node_id.clone(), crate::model::LearnerProgress {
                    next_index: log_index.saturating_add(1).max(INITIAL_LOG_INDEX),
                    match_index: log_index,
                    caught_up: true,
                });
            }
            ConfigChange::RemoveMember(node_id) => {
                self.voters.remove(node_id);
                self.witnesses.remove(node_id);
                self.learners.remove(node_id);
                self.learner_tracker.progress.remove(node_id);
            }
        }
    }
}

fn check_node_id(node_id: &str) -> Result<(), ReconfigError> {
    validate_identifier(node_id, "raft member node id").map_err(|_| ReconfigError::InvalidNodeId {
        node_id: node_id.to_owned(),
        detail: "must be 1..=256 ASCII alphanumeric, '-', '_', '.', or ':' bytes",
    })
}
