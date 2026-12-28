//! State machine transitions for Raft §4.1 dynamic single-server membership reconfiguration.

use alloc::collections::BTreeSet;

use super::error::ReconfigError;
use super::types::ConfigChange;
use super::types::DEFAULT_MIN_SAFE_VOTERS;
use super::types::MembershipSnapshot;
use super::types::MembershipTransition;
use super::types::NodeId;
use super::types::PendingConfigChange;
use super::validate::check_node_id;
use super::validate::validate_change;
use super::validate::validate_initial_members;
use crate::model::INITIAL_LOG_INDEX;
use crate::model::LearnerReplicationTracker;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Pure `#![no_std]` dynamic single-server Raft membership state machine (Raft §4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicMembershipState {
    pub(super) config_epoch: u64,
    pub(super) committed_config_epoch: u64,
    pub(super) min_safe_voters: usize,
    pub(super) require_learner_caught_up: bool,
    pub(super) voters: BTreeSet<NodeId>,
    pub(super) witnesses: BTreeSet<NodeId>,
    pub(super) learners: BTreeSet<NodeId>,
    pub(super) committed: MembershipSnapshot,
    pub(super) pending: Option<PendingConfigChange>,
    pub(super) last_config_log_index: u64,
    pub(super) learner_tracker: LearnerReplicationTracker,
}

impl DynamicMembershipState {
    /// Construct a dynamic membership state with explicit `min_safe_voters` floor.
    pub fn new(
        voters: impl IntoIterator<Item = NodeId>,
        witnesses: impl IntoIterator<Item = NodeId>,
        learners: impl IntoIterator<Item = NodeId>,
        min_safe_voters: usize,
    ) -> Result<Self, ReconfigError> {
        let validated = validate_initial_members(voters, witnesses, learners, min_safe_voters)?;
        let learner_vec: Vec<NodeId> = validated.learners.iter().cloned().collect();
        let committed = MembershipSnapshot {
            config_epoch: 1,
            voters: validated.voters.clone(),
            witnesses: validated.witnesses.clone(),
            learners: validated.learners.clone(),
        };
        Ok(Self {
            config_epoch: 1,
            committed_config_epoch: 1,
            min_safe_voters,
            require_learner_caught_up: true,
            voters: validated.voters,
            witnesses: validated.witnesses,
            learners: validated.learners,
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

    pub fn learner_tracker_mut(&mut self) -> &mut LearnerReplicationTracker {
        &mut self.learner_tracker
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

        validate_change(self, &change)?;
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
