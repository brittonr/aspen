//! Log replication, truncation, snapshot compaction/installation, and authoritative `C_auth`
//! advancement on [`DynamicMembershipState`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]

use alloc::collections::BTreeMap;

use super::error::ReconfigError;
use super::reconstruct::config_at_index;
use super::reconstruct::reconstruct_from_snapshot_and_suffix;
use super::rounds::QuorumRound;
use super::state::DynamicMembershipState;
use super::types::ConfigLogEntry;
use super::types::MembershipConfig;
use super::types::NodeId;
use super::types::SnapshotConfigBoundary;
use super::validate::validate_membership_config;
use crate::model::INITIAL_COMMIT_INDEX;
use crate::model::INITIAL_LOG_INDEX;
use crate::model::LearnerProgress;
use crate::model::LearnerReplicationTracker;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

impl DynamicMembershipState {
    /// Append a replicated [`ConfigLogEntry`] from a leader, deterministically reconstructing
    /// effective membership from `snapshot_boundary + retained_suffix` and cancelling stale quorum
    /// rounds if the active configuration changed.
    pub fn append_replicated_config(
        &mut self,
        entry: ConfigLogEntry,
        commit_index: u64,
    ) -> Result<Vec<QuorumRound>, ReconfigError> {
        let mut candidate_log = self.config_log.clone();
        candidate_log.insert(entry.log_index, entry);
        self.apply_reconstructed_log(candidate_log, commit_index)
    }

    /// Roll back any uncommitted configuration entries above `truncated_to_index`, reconstructing
    /// effective membership from `snapshot_boundary + retained_suffix` and cancelling stale quorum
    /// rounds.
    pub fn rollback_uncommitted(&mut self, truncated_to_index: u64) -> bool {
        let has_entries_above = self.config_log.keys().any(|index| *index > truncated_to_index)
            || self.pending.as_ref().is_some_and(|in_flight| truncated_to_index < in_flight.log_index);
        if !has_entries_above {
            return false;
        }
        self.truncate_suffix(truncated_to_index, truncated_to_index).is_ok()
    }

    /// Truncate all suffix configuration entries strictly above `truncated_to_index`, reconstruct
    /// effective membership from `snapshot_boundary + retained_suffix`, and cancel every in-flight
    /// quorum round bound to the superseded configuration.
    pub fn truncate_suffix(
        &mut self,
        truncated_to_index: u64,
        commit_index: u64,
    ) -> Result<Vec<QuorumRound>, ReconfigError> {
        let mut candidate_log = self.config_log.clone();
        candidate_log.retain(|index, _| *index <= truncated_to_index);
        let cancelled = self.apply_reconstructed_log(candidate_log, commit_index)?;
        let learner_vec: Vec<NodeId> = self.active_config.learners.iter().cloned().collect();
        self.learner_tracker = LearnerReplicationTracker::new_for_learners(
            &learner_vec,
            truncated_to_index.saturating_add(1).max(INITIAL_LOG_INDEX),
        );
        Ok(cancelled)
    }

    /// Install a snapshot configuration boundary. When `is_suffix_retained` is true, any suffix
    /// configuration entries above `boundary.last_included_index` are preserved and folded on top
    /// of `boundary.config`. Cancels stale quorum rounds if active configuration changed.
    pub fn install_snapshot(
        &mut self,
        boundary: SnapshotConfigBoundary,
        commit_index: u64,
        is_suffix_retained: bool,
    ) -> Result<Vec<QuorumRound>, ReconfigError> {
        validate_membership_config(&boundary.config, self.min_safe_voters)?;
        let retained: Vec<ConfigLogEntry> = if is_suffix_retained {
            self.config_log
                .values()
                .filter(|entry| entry.log_index > boundary.last_included_index)
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let reconstructed =
            reconstruct_from_snapshot_and_suffix(&boundary, &retained, commit_index, self.min_safe_voters)?;
        self.snapshot_boundary = boundary;
        self.config_log.clear();
        for entry in retained {
            self.config_log.insert(entry.log_index, entry);
        }
        self.committed_config = reconstructed.committed_config;
        self.active_config = reconstructed.active_config;
        self.pending = reconstructed.pending;
        self.last_config_log_index = reconstructed.last_config_log_index;
        self.sync_learner_tracker(self.last_config_log_index.saturating_add(1).max(INITIAL_LOG_INDEX));
        let cancelled = self
            .rounds
            .on_config_changed(self.active_config.config_epoch, self.active_config.config_ref.clone());
        self.last_cancelled_rounds = cancelled.clone();
        Ok(cancelled)
    }

    /// Compact local config history through `(last_included_index, last_included_term)` when
    /// taking a snapshot, preserving any retained suffix configuration entries above
    /// `last_included_index`.
    pub fn compact_snapshot(
        &mut self,
        last_included_index: u64,
        last_included_term: u64,
    ) -> Result<SnapshotConfigBoundary, ReconfigError> {
        let suffix: Vec<ConfigLogEntry> = self.config_log.values().cloned().collect();
        let boundary_config =
            config_at_index(&self.snapshot_boundary, &suffix, last_included_index, self.min_safe_voters)?;
        let boundary = SnapshotConfigBoundary {
            last_included_index,
            last_included_term,
            config: boundary_config,
        };
        self.snapshot_boundary = boundary.clone();
        self.config_log.retain(|index, _| *index > last_included_index);
        Ok(boundary)
    }

    /// Advance the authoritative committed configuration `C_auth` during a verified disk-loss
    /// rebuild after [`super::rebuild::verify_committed_removal`] proves a voter removal.
    pub fn advance_authoritative_config(
        &mut self,
        new_c_auth: MembershipConfig,
    ) -> Result<Vec<QuorumRound>, ReconfigError> {
        validate_membership_config(&new_c_auth, self.min_safe_voters)?;
        if new_c_auth.config_epoch <= self.committed_config.config_epoch {
            return Err(ReconfigError::NonMonotonicConfigEpoch {
                expected: self.committed_config.config_epoch.saturating_add(1),
                actual: new_c_auth.config_epoch,
            });
        }
        self.snapshot_boundary.config = new_c_auth.clone();
        self.config_log.retain(|_, entry| entry.config.config_epoch > new_c_auth.config_epoch);
        self.committed_config = new_c_auth.clone();
        self.active_config = new_c_auth;
        self.pending = None;
        self.sync_learner_tracker(self.last_config_log_index.saturating_add(1).max(INITIAL_LOG_INDEX));
        let cancelled = self
            .rounds
            .on_config_changed(self.active_config.config_epoch, self.active_config.config_ref.clone());
        self.last_cancelled_rounds = cancelled.clone();
        Ok(cancelled)
    }

    fn apply_reconstructed_log(
        &mut self,
        candidate_log: BTreeMap<u64, ConfigLogEntry>,
        commit_index: u64,
    ) -> Result<Vec<QuorumRound>, ReconfigError> {
        let suffix: Vec<ConfigLogEntry> = candidate_log
            .values()
            .filter(|entry| entry.log_index > self.snapshot_boundary.last_included_index)
            .cloned()
            .collect();
        let reconstructed =
            reconstruct_from_snapshot_and_suffix(&self.snapshot_boundary, &suffix, commit_index, self.min_safe_voters)?;
        self.config_log = candidate_log;
        self.committed_config = reconstructed.committed_config;
        self.active_config = reconstructed.active_config;
        self.pending = reconstructed.pending;
        self.last_config_log_index = reconstructed.last_config_log_index;
        self.sync_learner_tracker(self.last_config_log_index.saturating_add(1).max(INITIAL_LOG_INDEX));
        let cancelled = self
            .rounds
            .on_config_changed(self.active_config.config_epoch, self.active_config.config_ref.clone());
        self.last_cancelled_rounds = cancelled.clone();
        Ok(cancelled)
    }

    fn sync_learner_tracker(&mut self, default_next_index: u64) {
        self.learner_tracker.progress.retain(|node_id, _| self.active_config.learners.contains(node_id));
        for learner in &self.active_config.learners {
            self.learner_tracker.progress.entry(learner.clone()).or_insert(LearnerProgress {
                next_index: default_next_index,
                match_index: INITIAL_COMMIT_INDEX,
                caught_up: false,
            });
        }
    }
}
