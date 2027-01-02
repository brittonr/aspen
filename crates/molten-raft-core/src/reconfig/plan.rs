//! Read-only inspection, quorum intersection checks, and zero-downtime voter handoff planning.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A single-server voter handoff from an existing voter to a replacement node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoterHandoff<'a> {
    pub from_voter: &'a str,
    pub to_node: &'a str,
}

impl super::machine::DynamicMembershipState {
    pub const fn config_epoch(&self) -> u64 {
        self.active_config.config_epoch
    }

    pub fn config_ref(&self) -> &str {
        &self.active_config.config_ref
    }

    pub const fn committed_config_epoch(&self) -> u64 {
        self.committed_config.config_epoch
    }

    pub fn committed_config_ref(&self) -> &str {
        &self.committed_config.config_ref
    }

    pub const fn min_safe_voters(&self) -> u32 {
        self.min_safe_voters
    }

    pub fn active_config(&self) -> &super::types::MembershipConfig {
        &self.active_config
    }

    pub fn committed_config(&self) -> &super::types::MembershipConfig {
        &self.committed_config
    }

    pub fn snapshot_boundary(&self) -> &super::types::SnapshotConfigBoundary {
        &self.snapshot_boundary
    }

    pub fn config_log(&self) -> &alloc::collections::BTreeMap<u64, super::types::ConfigLogEntry> {
        &self.config_log
    }

    pub fn voters(&self) -> &alloc::collections::BTreeSet<super::types::NodeId> {
        &self.active_config.voters
    }

    pub fn witnesses(&self) -> &alloc::collections::BTreeSet<super::types::NodeId> {
        &self.active_config.witnesses
    }

    pub fn learners(&self) -> &alloc::collections::BTreeSet<super::types::NodeId> {
        &self.active_config.learners
    }

    pub fn committed_snapshot(&self) -> super::types::MembershipSnapshot {
        self.committed_config.to_snapshot()
    }

    pub fn pending(&self) -> Option<&super::types::PendingConfigChange> {
        self.pending.as_ref()
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn learner_tracker(&self) -> &crate::model::LearnerReplicationTracker {
        &self.learner_tracker
    }

    pub fn rounds(&self) -> &super::rounds::QuorumRoundTracker {
        &self.rounds
    }

    pub fn last_cancelled_rounds(&self) -> &[super::rounds::QuorumRound] {
        &self.last_cancelled_rounds
    }

    /// Total voting members (`voters + witnesses`); learners never inflate quorum.
    pub fn voting_count(&self) -> u32 {
        self.active_config.voting_count()
    }

    /// Strict-majority quorum for the active configuration.
    pub fn quorum_count(&self) -> u32 {
        self.active_config.quorum_count()
    }

    /// Sorted voting members (`voters` union `witnesses`).
    pub fn voting_members(&self) -> alloc::collections::BTreeSet<super::types::NodeId> {
        self.active_config.voting_members()
    }

    /// Every node appearing in the active, committed, or snapshot boundary configuration.
    pub fn known_members(&self) -> alloc::collections::BTreeSet<super::types::NodeId> {
        let mut known = self.active_config.all_members();
        known.extend(self.committed_config.all_members());
        known.extend(self.snapshot_boundary.config.all_members());
        known
    }

    /// Lookup a node's active [`crate::model::MemberRole`].
    pub fn role_of(&self, node_id: &str) -> Option<crate::model::MemberRole> {
        self.active_config.role_of(node_id)
    }

    /// Whether `node_id` is currently undergoing a pending self-removal from the voting cohort
    /// (so it may still lead until the removal entry commits, per Raft §4.1).
    pub fn is_pending_self_removal(&self, node_id: &str) -> bool {
        self.pending.as_ref().is_some_and(|pending| {
            pending.change.removes_voting_member()
                && pending.change.target_node() == node_id
                && self.committed_config.voters.contains(node_id)
        })
    }

    /// Verify the Raft §4.1 mathematical quorum-intersection invariant between the committed
    /// configuration `C_old` and the current configuration `C_new`:
    ///
    /// For single-server transitions: `quorum(C_old) + quorum(C_new) > |C_old ∪ C_new|`.
    pub fn quorum_intersects_committed(&self) -> bool {
        let old_voting = self.committed_config.voting_members();
        let new_voting = self.active_config.voting_members();
        let union_len = crate::model::count_u32(old_voting.union(&new_voting));
        self.committed_config.quorum_count().saturating_add(self.active_config.quorum_count()) > union_len
    }

    /// Plan a zero-downtime single-server voter handoff from `from_voter` to `to_node`.
    ///
    /// Always expands quorum BEFORE shrinking:
    /// - If `to_node` is not yet a member: `[AddLearner(to), PromoteVoter(to),
    ///   DemoteToLearner(from)]`
    /// - If `to_node` is already a learner: `[PromoteVoter(to), DemoteToLearner(from)]`
    pub fn plan_voter_handoff(
        &self,
        handoff: VoterHandoff<'_>,
    ) -> Result<Vec<super::types::ConfigChange>, super::fault::ReconfigError> {
        let VoterHandoff { from_voter, to_node } = handoff;
        super::checks::check_node_id(from_voter)?;
        super::checks::check_node_id(to_node)?;
        if from_voter == to_node {
            return Err(super::fault::ReconfigError::AlreadyMember {
                node_id: to_node.to_owned(),
                role: crate::model::MemberRole::Voter,
            });
        }
        match self.role_of(from_voter) {
            Some(crate::model::MemberRole::Voter) => {}
            Some(role) => {
                return Err(super::fault::ReconfigError::NotVoter {
                    node_id: from_voter.to_owned(),
                    role,
                });
            }
            None => return Err(super::fault::ReconfigError::UnknownMember(from_voter.to_owned())),
        }

        let mut plan = Vec::new();
        match self.role_of(to_node) {
            None => {
                if self.voting_count().saturating_add(1) > super::types::MAX_DYNAMIC_VOTERS {
                    return Err(super::fault::ReconfigError::VoterLimitExceeded {
                        max_voters: super::types::MAX_DYNAMIC_VOTERS,
                    });
                }
                if self.learners().len().saturating_add(1) > crate::model::MAX_STATIC_LEARNERS {
                    return Err(super::fault::ReconfigError::LearnerLimitExceeded {
                        max_learners: crate::model::MAX_STATIC_LEARNERS,
                    });
                }
                plan.push(super::types::ConfigChange::AddLearner(to_node.to_owned()));
                plan.push(super::types::ConfigChange::PromoteVoter(to_node.to_owned()));
                plan.push(super::types::ConfigChange::DemoteToLearner(from_voter.to_owned()));
            }
            Some(crate::model::MemberRole::Learner) => {
                if self.voting_count().saturating_add(1) > super::types::MAX_DYNAMIC_VOTERS {
                    return Err(super::fault::ReconfigError::VoterLimitExceeded {
                        max_voters: super::types::MAX_DYNAMIC_VOTERS,
                    });
                }
                plan.push(super::types::ConfigChange::PromoteVoter(to_node.to_owned()));
                plan.push(super::types::ConfigChange::DemoteToLearner(from_voter.to_owned()));
            }
            Some(role) => {
                return Err(super::fault::ReconfigError::AlreadyMember {
                    node_id: to_node.to_owned(),
                    role,
                });
            }
        }
        debug_assert!(plan.len() >= 2);
        debug_assert!(plan.len() <= 3);
        Ok(plan)
    }

    /// Project the active dynamic membership into a [`crate::model::ClusterMemberConfig`].
    pub fn to_cluster_member_config(&self, membership_ref: String) -> crate::model::ClusterMemberConfig {
        crate::model::ClusterMemberConfig {
            membership_ref,
            config_epoch: self.active_config.config_epoch,
            voters: self.active_config.voters.iter().cloned().collect(),
            witnesses: self.active_config.witnesses.iter().cloned().collect(),
            learners: self.active_config.learners.iter().cloned().collect(),
        }
    }
}
