//! State machine transitions for Raft §4.1 dynamic single-server membership reconfiguration
//! (`live-raft-dynamic-v1`).
// r[impl molten.consensus.dynamic_membership_and_multiraft]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Input for proposing a dynamic §4.1 configuration change with the current-term commit barrier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposeConfigRequest {
    pub log_index: u64,
    pub term: u64,
    pub commit_index: u64,
    pub commit_term: u64,
    pub change: super::types::ConfigChange,
    pub next_config_ref: String,
}

/// Pure `#![no_std]` dynamic single-server Raft membership state machine (Raft §4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicMembershipState {
    pub(super) min_safe_voters: u32,
    pub(super) require_learner_caught_up: bool,
    pub(super) snapshot_boundary: super::types::SnapshotConfigBoundary,
    pub(super) config_log: alloc::collections::BTreeMap<u64, super::types::ConfigLogEntry>,
    pub(super) committed_config: super::types::MembershipConfig,
    pub(super) active_config: super::types::MembershipConfig,
    pub(super) pending: Option<super::types::PendingConfigChange>,
    pub(super) last_config_log_index: u64,
    pub(super) learner_tracker: crate::model::LearnerReplicationTracker,
    pub(super) rounds: super::rounds::QuorumRoundTracker,
    pub(super) last_cancelled_rounds: Vec<super::rounds::QuorumRound>,
}

impl DynamicMembershipState {
    /// Construct a dynamic membership state from a validated initial
    /// [`super::types::MembershipConfig`].
    pub fn from_config(
        initial: super::types::MembershipConfig,
        min_safe_voters: u32,
    ) -> Result<Self, super::error::ReconfigError> {
        super::validate::validate_membership_config(&initial, min_safe_voters)?;
        let learner_vec: Vec<super::types::NodeId> = initial.learners.iter().cloned().collect();
        let rounds = super::rounds::QuorumRoundTracker::new(initial.config_epoch, initial.config_ref.clone());
        let snapshot_boundary = super::types::SnapshotConfigBoundary {
            last_included_index: crate::model::INITIAL_COMMIT_INDEX,
            last_included_term: crate::model::INITIAL_TERM,
            config: initial.clone(),
        };
        Ok(Self {
            min_safe_voters,
            require_learner_caught_up: true,
            snapshot_boundary,
            config_log: alloc::collections::BTreeMap::new(),
            committed_config: initial.clone(),
            active_config: initial,
            pending: None,
            last_config_log_index: crate::model::INITIAL_COMMIT_INDEX,
            learner_tracker: crate::model::LearnerReplicationTracker::new_for_learners(
                &learner_vec,
                crate::model::INITIAL_LOG_INDEX,
            ),
            rounds,
            last_cancelled_rounds: Vec::new(),
        })
    }

    /// Construct a dynamic membership state with explicit `min_safe_voters` floor.
    pub fn new(
        voters: impl IntoIterator<Item = super::types::NodeId>,
        witnesses: impl IntoIterator<Item = super::types::NodeId>,
        learners: impl IntoIterator<Item = super::types::NodeId>,
        min_safe_voters: u32,
    ) -> Result<Self, super::error::ReconfigError> {
        let validated = super::validate::validate_initial_members(voters, witnesses, learners, min_safe_voters)?;
        let initial = super::types::MembershipConfig {
            config_epoch: 1,
            config_ref: super::types::INITIAL_DYNAMIC_CONFIG_REF.to_owned(),
            voters: validated.voters,
            witnesses: validated.witnesses,
            learners: validated.learners,
        };
        Self::from_config(initial, min_safe_voters)
    }

    /// Construct a high-availability dynamic membership enforcing at least 3 voting members.
    pub fn new_ha(
        voters: impl IntoIterator<Item = super::types::NodeId>,
        witnesses: impl IntoIterator<Item = super::types::NodeId>,
        learners: impl IntoIterator<Item = super::types::NodeId>,
    ) -> Result<Self, super::error::ReconfigError> {
        Self::new(voters, witnesses, learners, super::types::DEFAULT_MIN_SAFE_VOTERS)
    }

    /// Reconstruct a [`DynamicMembershipState`] deterministically from a snapshot boundary
    /// configuration PLUS every configuration entry in the retained log suffix.
    pub fn reconstruct(
        snapshot_boundary: super::types::SnapshotConfigBoundary,
        retained_suffix_configs: Vec<super::types::ConfigLogEntry>,
        commit_index: u64,
        min_safe_voters: u32,
    ) -> Result<Self, super::error::ReconfigError> {
        let reconstructed = super::reconstruct::reconstruct_from_snapshot_and_suffix(
            &snapshot_boundary,
            &retained_suffix_configs,
            commit_index,
            min_safe_voters,
        )?;
        let learner_vec: Vec<super::types::NodeId> = reconstructed.active_config.learners.iter().cloned().collect();
        let next_index = reconstructed.last_config_log_index.saturating_add(1).max(crate::model::INITIAL_LOG_INDEX);
        let rounds = super::rounds::QuorumRoundTracker::new(
            reconstructed.active_config.config_epoch,
            reconstructed.active_config.config_ref.clone(),
        );
        let config_log = retained_suffix_configs
            .into_iter()
            .take(crate::model::MAX_REPLICA_LOG_ENTRIES)
            .map(|entry| (entry.log_index, entry))
            .collect::<alloc::collections::BTreeMap<_, _>>();
        Ok(Self {
            min_safe_voters,
            require_learner_caught_up: true,
            snapshot_boundary,
            config_log,
            committed_config: reconstructed.committed_config,
            active_config: reconstructed.active_config,
            pending: reconstructed.pending,
            last_config_log_index: reconstructed.last_config_log_index,
            learner_tracker: crate::model::LearnerReplicationTracker::new_for_learners(&learner_vec, next_index),
            rounds,
            last_cancelled_rounds: Vec::new(),
        })
    }

    /// Enable or disable requiring a learner to be marked caught-up in
    /// [`crate::model::LearnerReplicationTracker`] before
    /// [`super::types::ConfigChange::PromoteVoter`] is admitted.
    pub fn with_require_learner_caught_up(mut self, is_required: bool) -> Self {
        self.require_learner_caught_up = is_required;
        self
    }

    pub fn learner_tracker_mut(&mut self) -> &mut crate::model::LearnerReplicationTracker {
        &mut self.learner_tracker
    }

    pub fn rounds_mut(&mut self) -> &mut super::rounds::QuorumRoundTracker {
        &mut self.rounds
    }

    /// Propose a single-server Raft §4.1 configuration change enforcing the **current-term commit
    /// barrier**, at-most-one uncommitted configuration entry, canonical `(config_epoch,
    /// config_ref)`, and cancellation of all in-flight quorum rounds bound to the superseded
    /// configuration.
    pub fn propose_with_barrier(
        &mut self,
        request: ProposeConfigRequest,
    ) -> Result<super::types::MembershipTransition, super::error::ReconfigError> {
        if request.term == crate::model::INITIAL_TERM
            || request.commit_index == crate::model::INITIAL_COMMIT_INDEX
            || request.commit_term != request.term
        {
            return Err(super::error::ReconfigError::CurrentTermCommitRequired {
                term: request.term,
                commit_index: request.commit_index,
            });
        }
        self.propose_unchecked_barrier(request.log_index, request.term, request.change, request.next_config_ref)
    }

    /// Propose a single-server Raft §4.1 configuration change at `(log_index, term)` using a
    /// deterministic distinct `config_ref` derived from `(next_epoch, log_index, term)`.
    pub fn propose(
        &mut self,
        log_index: u64,
        term: u64,
        change: super::types::ConfigChange,
    ) -> Result<super::types::MembershipTransition, super::error::ReconfigError> {
        let next_epoch =
            self.active_config.config_epoch.checked_add(1).ok_or(super::error::ReconfigError::EpochOverflow)?;
        let synthetic_ref = deterministic_epoch_ref(next_epoch, log_index, term);
        self.propose_unchecked_barrier(log_index, term, change, synthetic_ref)
    }

    /// Commit any pending configuration change whose `log_index <= commit_index`.
    pub fn commit(
        &mut self,
        commit_index: u64,
    ) -> Result<Option<super::types::PendingConfigChange>, super::error::ReconfigError> {
        let Some(in_flight) = self.pending.as_ref() else {
            return Ok(None);
        };
        if commit_index < in_flight.log_index {
            return Err(super::error::ReconfigError::CommitIndexBeforePending {
                commit_index,
                pending_index: in_flight.log_index,
            });
        }
        let committed_change = self.pending.take();
        self.committed_config = self.active_config.clone();
        Ok(committed_change)
    }

    /// Advance commit index without failing when a pending configuration entry lies above
    /// `commit_index`. Returns `Some(committed_change)` if this call committed the pending entry.
    pub fn advance_commit(&mut self, commit_index: u64) -> Option<super::types::PendingConfigChange> {
        let is_ready = self.pending.as_ref().is_some_and(|in_flight| commit_index >= in_flight.log_index);
        if !is_ready {
            return None;
        }
        let committed_change = self.pending.take();
        self.committed_config = self.active_config.clone();
        committed_change
    }

    fn propose_unchecked_barrier(
        &mut self,
        log_index: u64,
        term: u64,
        change: super::types::ConfigChange,
        next_config_ref: String,
    ) -> Result<super::types::MembershipTransition, super::error::ReconfigError> {
        if let Some(in_flight) = &self.pending {
            return Err(super::error::ReconfigError::PendingChangeInFlight {
                pending_index: in_flight.log_index,
                pending_term: in_flight.term,
            });
        }
        if log_index == 0 || log_index <= self.last_config_log_index {
            return Err(super::error::ReconfigError::LogIndexNotMonotonic {
                last_index: self.last_config_log_index,
                proposed_index: log_index,
            });
        }
        super::validate::check_config_ref(&next_config_ref)?;
        if next_config_ref == self.active_config.config_ref {
            return Err(super::error::ReconfigError::DuplicateConfigRef {
                config_ref: next_config_ref,
            });
        }
        let next_epoch =
            self.active_config.config_epoch.checked_add(1).ok_or(super::error::ReconfigError::EpochOverflow)?;
        let tracker = self.require_learner_caught_up.then_some(&self.learner_tracker);
        super::validate::validate_change_against_config(&self.active_config, self.min_safe_voters, tracker, &change)?;

        let previous_epoch = self.active_config.config_epoch;
        let previous_config_ref = self.active_config.config_ref.clone();
        let previous_voting_count = self.active_config.voting_count();
        let previous_quorum = self.active_config.quorum_count();

        let next_config =
            super::validate::apply_change_to_config(&self.active_config, &change, next_epoch, next_config_ref.clone());
        self.update_learner_tracker_for_change(&change, log_index);

        let entry = super::types::ConfigLogEntry {
            log_index,
            term,
            change: change.clone(),
            config: next_config.clone(),
        };
        let pending = super::types::PendingConfigChange {
            log_index,
            term,
            config_epoch: next_epoch,
            config_ref: next_config_ref.clone(),
            change,
        };
        self.config_log.insert(log_index, entry);
        self.active_config = next_config;
        self.last_config_log_index = log_index;
        self.pending = Some(pending.clone());
        self.last_cancelled_rounds = self.rounds.on_config_changed(next_epoch, next_config_ref.clone());

        Ok(super::types::MembershipTransition {
            pending,
            previous_epoch,
            new_epoch: next_epoch,
            previous_config_ref,
            new_config_ref: next_config_ref,
            previous_quorum,
            new_quorum: self.active_config.quorum_count(),
            previous_voting_count,
            new_voting_count: self.active_config.voting_count(),
        })
    }

    fn update_learner_tracker_for_change(&mut self, change: &super::types::ConfigChange, log_index: u64) {
        match change {
            super::types::ConfigChange::AddLearner(node_id) => {
                self.learner_tracker.progress.insert(node_id.clone(), crate::model::LearnerProgress {
                    next_index: log_index.saturating_add(1).max(crate::model::INITIAL_LOG_INDEX),
                    match_index: 0,
                    caught_up: false,
                });
            }
            super::types::ConfigChange::PromoteVoter(node_id)
            | super::types::ConfigChange::RemoveVoter(node_id)
            | super::types::ConfigChange::RemoveMember(node_id) => {
                self.learner_tracker.progress.remove(node_id);
            }
            super::types::ConfigChange::DemoteToLearner(node_id) => {
                self.learner_tracker.progress.insert(node_id.clone(), crate::model::LearnerProgress {
                    next_index: log_index.saturating_add(1).max(crate::model::INITIAL_LOG_INDEX),
                    match_index: log_index,
                    caught_up: true,
                });
            }
        }
    }
}

fn deterministic_epoch_ref(epoch: u64, log_index: u64, term: u64) -> String {
    format!("blake3:{epoch:016x}{log_index:016x}{term:016x}{epoch:016x}")
}
