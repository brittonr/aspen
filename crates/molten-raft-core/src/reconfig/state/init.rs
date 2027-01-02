//! Constructors and deterministic reconstruction for [`super::DynamicMembershipState`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]

use alloc::borrow::ToOwned;

impl super::DynamicMembershipState {
    /// Construct a dynamic membership state from a validated initial
    /// [`crate::topology::types::MembershipConfig`].
    pub fn from_config(
        initial: crate::topology::types::MembershipConfig,
        min_safe_voters: u32,
    ) -> Result<Self, crate::topology::fault::ReconfigError> {
        crate::topology::checks::validate_membership_config(&initial, min_safe_voters)?;
        let learner_vec: alloc::vec::Vec<crate::topology::types::NodeId> = initial.learners.iter().cloned().collect();
        let rounds = crate::topology::rounds::QuorumRoundTracker::new(initial.config_epoch, initial.config_ref.clone());
        let snapshot_boundary = crate::topology::types::SnapshotConfigBoundary {
            last_included_index: crate::model::INITIAL_COMMIT_INDEX,
            last_included_term: crate::model::INITIAL_TERM,
            config: initial.clone(),
        };
        debug_assert!(initial.config_epoch > 0);
        debug_assert_eq!(learner_vec.len(), initial.learners.len());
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
            last_cancelled_rounds: alloc::vec::Vec::new(),
        })
    }

    /// Construct a dynamic membership state with explicit `min_safe_voters` floor.
    pub fn new(
        voters: impl IntoIterator<Item = crate::topology::types::NodeId>,
        witnesses: impl IntoIterator<Item = crate::topology::types::NodeId>,
        learners: impl IntoIterator<Item = crate::topology::types::NodeId>,
        min_safe_voters: u32,
    ) -> Result<Self, crate::topology::fault::ReconfigError> {
        let validated =
            crate::topology::checks::validate_initial_members(voters, witnesses, learners, min_safe_voters)?;
        let initial = crate::topology::types::MembershipConfig {
            config_epoch: 1,
            config_ref: crate::topology::types::INITIAL_DYNAMIC_CONFIG_REF.to_owned(),
            voters: validated.voters,
            witnesses: validated.witnesses,
            learners: validated.learners,
        };
        Self::from_config(initial, min_safe_voters)
    }

    /// Construct a high-availability dynamic membership enforcing at least 3 voting members.
    pub fn new_ha(
        voters: impl IntoIterator<Item = crate::topology::types::NodeId>,
        witnesses: impl IntoIterator<Item = crate::topology::types::NodeId>,
        learners: impl IntoIterator<Item = crate::topology::types::NodeId>,
    ) -> Result<Self, crate::topology::fault::ReconfigError> {
        Self::new(voters, witnesses, learners, crate::topology::types::DEFAULT_MIN_SAFE_VOTERS)
    }

    /// Reconstruct a [`DynamicMembershipState`] deterministically from a snapshot boundary
    /// configuration PLUS every configuration entry in the retained log suffix.
    pub fn reconstruct(
        snapshot_boundary: crate::topology::types::SnapshotConfigBoundary,
        retained_suffix_configs: alloc::vec::Vec<crate::topology::types::ConfigLogEntry>,
        commit_index: u64,
        min_safe_voters: u32,
    ) -> Result<Self, crate::topology::fault::ReconfigError> {
        let reconstructed = crate::topology::replay::reconstruct_from_snapshot_and_suffix(
            &snapshot_boundary,
            &retained_suffix_configs,
            commit_index,
            min_safe_voters,
        )?;
        let learner_vec: alloc::vec::Vec<crate::topology::types::NodeId> =
            reconstructed.active_config.learners.iter().cloned().collect();
        let next_index = reconstructed.last_config_log_index.saturating_add(1).max(crate::model::INITIAL_LOG_INDEX);
        let rounds = crate::topology::rounds::QuorumRoundTracker::new(
            reconstructed.active_config.config_epoch,
            reconstructed.active_config.config_ref.clone(),
        );
        let config_log = retained_suffix_configs
            .into_iter()
            .take(crate::model::MAX_REPLICA_LOG_ENTRIES)
            .map(|entry| (entry.log_index, entry))
            .collect::<alloc::collections::BTreeMap<_, _>>();
        debug_assert!(reconstructed.last_config_log_index >= snapshot_boundary.last_included_index);
        debug_assert!(next_index >= crate::model::INITIAL_LOG_INDEX);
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
            last_cancelled_rounds: alloc::vec::Vec::new(),
        })
    }
}
