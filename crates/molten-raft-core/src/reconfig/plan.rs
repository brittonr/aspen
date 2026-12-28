//! Read-only inspection, quorum intersection checks, and zero-downtime voter handoff planning.

use alloc::collections::BTreeSet;

use super::error::ReconfigError;
use super::state::DynamicMembershipState;
use super::types::ConfigChange;
use super::types::MAX_DYNAMIC_VOTERS;
use super::types::MembershipSnapshot;
use super::types::NodeId;
use super::types::PendingConfigChange;
use super::validate::check_node_id;
use crate::model::ClusterMemberConfig;
use crate::model::LearnerReplicationTracker;
use crate::model::MAX_STATIC_LEARNERS;
use crate::model::MemberRole;
use crate::model::majority_quorum;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

impl DynamicMembershipState {
    pub const fn config_epoch(&self) -> u64 {
        self.config_epoch
    }

    pub const fn committed_config_epoch(&self) -> u64 {
        self.committed_config_epoch
    }

    pub const fn min_safe_voters(&self) -> usize {
        self.min_safe_voters
    }

    pub(super) const fn require_learner_caught_up(&self) -> bool {
        self.require_learner_caught_up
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
}
