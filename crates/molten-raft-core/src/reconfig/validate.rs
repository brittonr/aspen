//! Pure validation rules for Raft §4.1 dynamic single-server membership reconfiguration.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

use alloc::collections::BTreeSet;

use super::error::ReconfigError;
use super::types::ABSOLUTE_MIN_VOTERS;
use super::types::ConfigChange;
use super::types::MAX_DYNAMIC_VOTERS;
use super::types::MembershipConfig;
use super::types::NodeId;
use crate::denial::refs::check_content_ref;
use crate::denial::refs::validate_identifier;
use crate::model::LearnerReplicationTracker;
use crate::model::MAX_STATIC_LEARNERS;
use crate::model::MemberRole;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) struct ValidatedInitialMembers {
    pub(super) voters: BTreeSet<NodeId>,
    pub(super) witnesses: BTreeSet<NodeId>,
    pub(super) learners: BTreeSet<NodeId>,
}

pub(super) fn check_node_id(node_id: &str) -> Result<(), ReconfigError> {
    validate_identifier(node_id, "raft member node id").map_err(|_| ReconfigError::InvalidNodeId {
        node_id: node_id.to_owned(),
        detail: "must be 1..=256 ASCII alphanumeric, '-', '_', '.', or ':' bytes",
    })
}

pub(super) fn check_config_ref(config_ref: &str) -> Result<(), ReconfigError> {
    check_content_ref(config_ref).map_err(|_| ReconfigError::InvalidConfigRef {
        detail: "must be blake3:<64 lowercase hex chars>",
    })
}

pub(super) fn validate_membership_config(config: &MembershipConfig, min_safe_voters: u32) -> Result<(), ReconfigError> {
    if config.config_epoch == 0 {
        return Err(ReconfigError::NonMonotonicConfigEpoch { expected: 1, actual: 0 });
    }
    check_config_ref(&config.config_ref)?;
    let _validated = validate_initial_members(
        config.voters.iter().cloned(),
        config.witnesses.iter().cloned(),
        config.learners.iter().cloned(),
        min_safe_voters,
    )?;
    Ok(())
}

pub(super) fn validate_initial_members(
    voters: impl IntoIterator<Item = NodeId>,
    witnesses: impl IntoIterator<Item = NodeId>,
    learners: impl IntoIterator<Item = NodeId>,
    min_safe_voters: u32,
) -> Result<ValidatedInitialMembers, ReconfigError> {
    let voter_set = collect_unique_members(voters, &BTreeSet::new())?;
    let witness_set = collect_unique_members(witnesses, &voter_set)?;
    let voting_seen: BTreeSet<NodeId> = voter_set.union(&witness_set).cloned().collect();
    let learner_set = collect_unique_members(learners, &voting_seen)?;

    if voter_set.is_empty() {
        return Err(ReconfigError::NoEligibleLeaderWouldRemain);
    }
    let voting_total = crate::model::count_u32(&voter_set).saturating_add(crate::model::count_u32(&witness_set));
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

    Ok(ValidatedInitialMembers {
        voters: voter_set,
        witnesses: witness_set,
        learners: learner_set,
    })
}

fn collect_unique_members(
    members: impl IntoIterator<Item = NodeId>,
    already_seen: &BTreeSet<NodeId>,
) -> Result<BTreeSet<NodeId>, ReconfigError> {
    let mut set = BTreeSet::new();
    for node_id in members {
        check_node_id(&node_id)?;
        if already_seen.contains(&node_id) || !set.insert(node_id.clone()) {
            return Err(ReconfigError::DuplicateInitialMember(node_id));
        }
    }
    Ok(set)
}

/// Validate applying one single-server [`ConfigChange`] to `config`.
pub(super) fn validate_change_against_config(
    config: &MembershipConfig,
    min_safe_voters: u32,
    learner_tracker: Option<&LearnerReplicationTracker>,
    change: &ConfigChange,
) -> Result<(), ReconfigError> {
    check_node_id(change.target_node())?;
    match change {
        ConfigChange::AddLearner(node_id) => validate_add_learner(config, node_id),
        ConfigChange::PromoteVoter(node_id) => validate_promote_voter(config, learner_tracker, node_id),
        ConfigChange::RemoveVoter(node_id) => validate_remove_voter(config, min_safe_voters, node_id),
        ConfigChange::DemoteToLearner(node_id) => validate_demote_to_learner(config, min_safe_voters, node_id),
        ConfigChange::RemoveMember(node_id) => validate_remove_member(config, min_safe_voters, node_id),
    }
}

fn validate_add_learner(config: &MembershipConfig, node_id: &NodeId) -> Result<(), ReconfigError> {
    if let Some(role) = config.role_of(node_id) {
        return Err(ReconfigError::AlreadyMember {
            node_id: node_id.clone(),
            role,
        });
    }
    if config.learners.len() >= MAX_STATIC_LEARNERS {
        return Err(ReconfigError::LearnerLimitExceeded {
            max_learners: MAX_STATIC_LEARNERS,
        });
    }
    Ok(())
}

fn validate_promote_voter(
    config: &MembershipConfig,
    learner_tracker: Option<&LearnerReplicationTracker>,
    node_id: &NodeId,
) -> Result<(), ReconfigError> {
    match config.role_of(node_id) {
        None => Err(ReconfigError::UnknownMember(node_id.clone())),
        Some(MemberRole::Learner) => {
            if learner_tracker.is_some_and(|tracker| !tracker.is_caught_up(node_id)) {
                return Err(ReconfigError::LearnerNotCaughtUp(node_id.clone()));
            }
            if config.voting_count() >= MAX_DYNAMIC_VOTERS {
                return Err(ReconfigError::VoterLimitExceeded {
                    max_voters: MAX_DYNAMIC_VOTERS,
                });
            }
            Ok(())
        }
        Some(role) => Err(ReconfigError::NotLearner {
            node_id: node_id.clone(),
            role,
        }),
    }
}

fn validate_remove_voter(
    config: &MembershipConfig,
    min_safe_voters: u32,
    node_id: &NodeId,
) -> Result<(), ReconfigError> {
    match config.role_of(node_id) {
        None => Err(ReconfigError::UnknownMember(node_id.clone())),
        Some(MemberRole::Voter) => {
            if config.voters.len() <= 1 {
                return Err(ReconfigError::NoEligibleLeaderWouldRemain);
            }
            check_shrink_floor(config, min_safe_voters)
        }
        Some(MemberRole::Witness) => check_shrink_floor(config, min_safe_voters),
        Some(MemberRole::Learner) => Err(ReconfigError::NotVoter {
            node_id: node_id.clone(),
            role: MemberRole::Learner,
        }),
    }
}

fn validate_demote_to_learner(
    config: &MembershipConfig,
    min_safe_voters: u32,
    node_id: &NodeId,
) -> Result<(), ReconfigError> {
    match config.role_of(node_id) {
        None => Err(ReconfigError::UnknownMember(node_id.clone())),
        Some(MemberRole::Voter) => {
            if config.voters.len() <= 1 {
                return Err(ReconfigError::NoEligibleLeaderWouldRemain);
            }
            check_shrink_floor(config, min_safe_voters)?;
            if config.learners.len() >= MAX_STATIC_LEARNERS {
                return Err(ReconfigError::LearnerLimitExceeded {
                    max_learners: MAX_STATIC_LEARNERS,
                });
            }
            Ok(())
        }
        Some(role) => Err(ReconfigError::NotVoter {
            node_id: node_id.clone(),
            role,
        }),
    }
}

fn validate_remove_member(
    config: &MembershipConfig,
    min_safe_voters: u32,
    node_id: &NodeId,
) -> Result<(), ReconfigError> {
    match config.role_of(node_id) {
        None => Err(ReconfigError::UnknownMember(node_id.clone())),
        Some(MemberRole::Learner) => Ok(()),
        Some(MemberRole::Voter) => {
            if config.voters.len() <= 1 {
                return Err(ReconfigError::NoEligibleLeaderWouldRemain);
            }
            check_shrink_floor(config, min_safe_voters)
        }
        Some(MemberRole::Witness) => check_shrink_floor(config, min_safe_voters),
    }
}

fn check_shrink_floor(config: &MembershipConfig, min_safe_voters: u32) -> Result<(), ReconfigError> {
    if config.voting_count().saturating_sub(1) < min_safe_voters {
        return Err(ReconfigError::QuorumWouldDropBelowMinimum {
            current_voters: config.voting_count(),
            min_voters: min_safe_voters,
        });
    }
    Ok(())
}

/// Pure application of one validated [`ConfigChange`] onto `base`, producing the next
/// [`MembershipConfig`] at `(next_epoch, next_config_ref)`.
pub(super) fn apply_change_to_config(
    base: &MembershipConfig,
    change: &ConfigChange,
    next_epoch: u64,
    next_config_ref: String,
) -> MembershipConfig {
    let mut next = MembershipConfig {
        config_epoch: next_epoch,
        config_ref: next_config_ref,
        voters: base.voters.clone(),
        witnesses: base.witnesses.clone(),
        learners: base.learners.clone(),
    };
    match change {
        ConfigChange::AddLearner(node_id) => {
            next.learners.insert(node_id.clone());
        }
        ConfigChange::PromoteVoter(node_id) => {
            next.learners.remove(node_id);
            next.voters.insert(node_id.clone());
        }
        ConfigChange::RemoveVoter(node_id) => {
            next.voters.remove(node_id);
            next.witnesses.remove(node_id);
        }
        ConfigChange::DemoteToLearner(node_id) => {
            next.voters.remove(node_id);
            next.learners.insert(node_id.clone());
        }
        ConfigChange::RemoveMember(node_id) => {
            next.voters.remove(node_id);
            next.witnesses.remove(node_id);
            next.learners.remove(node_id);
        }
    }
    next
}
