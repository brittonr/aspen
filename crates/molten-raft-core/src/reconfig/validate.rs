//! Pure validation rules for Raft §4.1 dynamic single-server membership reconfiguration.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) struct ValidatedInitialMembers {
    pub(super) voters: alloc::collections::BTreeSet<super::types::NodeId>,
    pub(super) witnesses: alloc::collections::BTreeSet<super::types::NodeId>,
    pub(super) learners: alloc::collections::BTreeSet<super::types::NodeId>,
}

pub(super) fn check_node_id(node_id: &str) -> Result<(), super::fault::ReconfigError> {
    crate::denial::refs::validate_identifier(node_id, crate::denial::refs::FieldLabel("raft member node id")).map_err(
        |_| super::fault::ReconfigError::InvalidNodeId {
            node_id: node_id.to_owned(),
            detail: "must be 1..=256 ASCII alphanumeric, '-', '_', '.', or ':' bytes",
        },
    )
}

pub(super) fn check_config_ref(config_ref: &str) -> Result<(), super::fault::ReconfigError> {
    crate::denial::refs::check_content_ref(config_ref).map_err(|_| super::fault::ReconfigError::InvalidConfigRef {
        detail: "must be blake3:<64 lowercase hex chars>",
    })
}

pub(super) fn validate_membership_config(
    config: &super::types::MembershipConfig,
    min_safe_voters: u32,
) -> Result<(), super::fault::ReconfigError> {
    if config.config_epoch == 0 {
        return Err(super::fault::ReconfigError::NonMonotonicConfigEpoch { expected: 1, actual: 0 });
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
    voters: impl IntoIterator<Item = super::types::NodeId>,
    witnesses: impl IntoIterator<Item = super::types::NodeId>,
    learners: impl IntoIterator<Item = super::types::NodeId>,
    min_safe_voters: u32,
) -> Result<ValidatedInitialMembers, super::fault::ReconfigError> {
    let voter_set = collect_unique_members(voters, &alloc::collections::BTreeSet::new())?;
    let witness_set = collect_unique_members(witnesses, &voter_set)?;
    let voting_seen: alloc::collections::BTreeSet<super::types::NodeId> =
        voter_set.union(&witness_set).cloned().collect();
    let learner_set = collect_unique_members(learners, &voting_seen)?;

    if voter_set.is_empty() {
        return Err(super::fault::ReconfigError::NoEligibleLeaderWouldRemain);
    }
    let voting_total = crate::model::count_u32(&voter_set).saturating_add(crate::model::count_u32(&witness_set));
    if min_safe_voters < super::types::ABSOLUTE_MIN_VOTERS || voting_total < min_safe_voters {
        return Err(super::fault::ReconfigError::InvalidMinimumVoters {
            min_safe_voters,
            initial_voting_count: voting_total,
        });
    }
    if voting_total > super::types::MAX_DYNAMIC_VOTERS {
        return Err(super::fault::ReconfigError::VoterLimitExceeded {
            max_voters: super::types::MAX_DYNAMIC_VOTERS,
        });
    }
    if learner_set.len() > crate::model::MAX_STATIC_LEARNERS {
        return Err(super::fault::ReconfigError::LearnerLimitExceeded {
            max_learners: crate::model::MAX_STATIC_LEARNERS,
        });
    }
    debug_assert!(!voter_set.is_empty());
    debug_assert!(voting_total >= min_safe_voters);

    Ok(ValidatedInitialMembers {
        voters: voter_set,
        witnesses: witness_set,
        learners: learner_set,
    })
}

fn collect_unique_members(
    members: impl IntoIterator<Item = super::types::NodeId>,
    already_seen: &alloc::collections::BTreeSet<super::types::NodeId>,
) -> Result<alloc::collections::BTreeSet<super::types::NodeId>, super::fault::ReconfigError> {
    let mut set = alloc::collections::BTreeSet::new();
    for node_id in members {
        check_node_id(&node_id)?;
        if already_seen.contains(&node_id) || !set.insert(node_id.clone()) {
            return Err(super::fault::ReconfigError::DuplicateInitialMember(node_id));
        }
    }
    Ok(set)
}

/// Validate applying one single-server [`super::types::ConfigChange`] to `config`.
pub(super) fn validate_change_against_config(
    config: &super::types::MembershipConfig,
    min_safe_voters: u32,
    learner_tracker: Option<&crate::model::LearnerReplicationTracker>,
    change: &super::types::ConfigChange,
) -> Result<(), super::fault::ReconfigError> {
    check_node_id(change.target_node())?;
    match change {
        super::types::ConfigChange::AddLearner(node_id) => validate_add_learner(config, node_id),
        super::types::ConfigChange::PromoteVoter(node_id) => validate_promote_voter(config, learner_tracker, node_id),
        super::types::ConfigChange::RemoveVoter(node_id) => validate_remove_voter(config, min_safe_voters, node_id),
        super::types::ConfigChange::DemoteToLearner(node_id) => {
            validate_demote_to_learner(config, min_safe_voters, node_id)
        }
        super::types::ConfigChange::RemoveMember(node_id) => validate_remove_member(config, min_safe_voters, node_id),
    }
}

fn validate_add_learner(
    config: &super::types::MembershipConfig,
    node_id: &super::types::NodeId,
) -> Result<(), super::fault::ReconfigError> {
    if let Some(role) = config.role_of(node_id) {
        return Err(super::fault::ReconfigError::AlreadyMember {
            node_id: node_id.clone(),
            role,
        });
    }
    if config.learners.len() >= crate::model::MAX_STATIC_LEARNERS {
        return Err(super::fault::ReconfigError::LearnerLimitExceeded {
            max_learners: crate::model::MAX_STATIC_LEARNERS,
        });
    }
    Ok(())
}

fn validate_promote_voter(
    config: &super::types::MembershipConfig,
    learner_tracker: Option<&crate::model::LearnerReplicationTracker>,
    node_id: &super::types::NodeId,
) -> Result<(), super::fault::ReconfigError> {
    match config.role_of(node_id) {
        None => Err(super::fault::ReconfigError::UnknownMember(node_id.clone())),
        Some(crate::model::MemberRole::Learner) => {
            if learner_tracker.is_some_and(|tracker| !tracker.is_caught_up(node_id)) {
                return Err(super::fault::ReconfigError::LearnerNotCaughtUp(node_id.clone()));
            }
            if config.voting_count() >= super::types::MAX_DYNAMIC_VOTERS {
                return Err(super::fault::ReconfigError::VoterLimitExceeded {
                    max_voters: super::types::MAX_DYNAMIC_VOTERS,
                });
            }
            Ok(())
        }
        Some(role) => Err(super::fault::ReconfigError::NotLearner {
            node_id: node_id.clone(),
            role,
        }),
    }
}

fn validate_remove_voter(
    config: &super::types::MembershipConfig,
    min_safe_voters: u32,
    node_id: &super::types::NodeId,
) -> Result<(), super::fault::ReconfigError> {
    match config.role_of(node_id) {
        None => Err(super::fault::ReconfigError::UnknownMember(node_id.clone())),
        Some(crate::model::MemberRole::Voter) => {
            if config.voters.len() <= 1 {
                return Err(super::fault::ReconfigError::NoEligibleLeaderWouldRemain);
            }
            check_shrink_floor(config, min_safe_voters)
        }
        Some(crate::model::MemberRole::Witness) => check_shrink_floor(config, min_safe_voters),
        Some(crate::model::MemberRole::Learner) => Err(super::fault::ReconfigError::NotVoter {
            node_id: node_id.clone(),
            role: crate::model::MemberRole::Learner,
        }),
    }
}

fn validate_demote_to_learner(
    config: &super::types::MembershipConfig,
    min_safe_voters: u32,
    node_id: &super::types::NodeId,
) -> Result<(), super::fault::ReconfigError> {
    match config.role_of(node_id) {
        None => Err(super::fault::ReconfigError::UnknownMember(node_id.clone())),
        Some(crate::model::MemberRole::Voter) => {
            if config.voters.len() <= 1 {
                return Err(super::fault::ReconfigError::NoEligibleLeaderWouldRemain);
            }
            check_shrink_floor(config, min_safe_voters)?;
            if config.learners.len() >= crate::model::MAX_STATIC_LEARNERS {
                return Err(super::fault::ReconfigError::LearnerLimitExceeded {
                    max_learners: crate::model::MAX_STATIC_LEARNERS,
                });
            }
            Ok(())
        }
        Some(role) => Err(super::fault::ReconfigError::NotVoter {
            node_id: node_id.clone(),
            role,
        }),
    }
}

fn validate_remove_member(
    config: &super::types::MembershipConfig,
    min_safe_voters: u32,
    node_id: &super::types::NodeId,
) -> Result<(), super::fault::ReconfigError> {
    match config.role_of(node_id) {
        None => Err(super::fault::ReconfigError::UnknownMember(node_id.clone())),
        Some(crate::model::MemberRole::Learner) => Ok(()),
        Some(crate::model::MemberRole::Voter) => {
            if config.voters.len() <= 1 {
                return Err(super::fault::ReconfigError::NoEligibleLeaderWouldRemain);
            }
            check_shrink_floor(config, min_safe_voters)
        }
        Some(crate::model::MemberRole::Witness) => check_shrink_floor(config, min_safe_voters),
    }
}

fn check_shrink_floor(
    config: &super::types::MembershipConfig,
    min_safe_voters: u32,
) -> Result<(), super::fault::ReconfigError> {
    if config.voting_count().saturating_sub(1) < min_safe_voters {
        return Err(super::fault::ReconfigError::QuorumWouldDropBelowMinimum {
            current_voters: config.voting_count(),
            min_voters: min_safe_voters,
        });
    }
    Ok(())
}

/// Pure application of one validated [`super::types::ConfigChange`] onto `base`, producing the next
/// [`super::types::MembershipConfig`] at `(next_epoch, next_config_ref)`.
pub(super) fn apply_change_to_config(
    base: &super::types::MembershipConfig,
    change: &super::types::ConfigChange,
    next_epoch: u64,
    next_config_ref: String,
) -> super::types::MembershipConfig {
    let mut next = super::types::MembershipConfig {
        config_epoch: next_epoch,
        config_ref: next_config_ref,
        voters: base.voters.clone(),
        witnesses: base.witnesses.clone(),
        learners: base.learners.clone(),
    };
    match change {
        super::types::ConfigChange::AddLearner(node_id) => {
            next.learners.insert(node_id.clone());
        }
        super::types::ConfigChange::PromoteVoter(node_id) => {
            next.learners.remove(node_id);
            next.voters.insert(node_id.clone());
        }
        super::types::ConfigChange::RemoveVoter(node_id) => {
            next.voters.remove(node_id);
            next.witnesses.remove(node_id);
        }
        super::types::ConfigChange::DemoteToLearner(node_id) => {
            next.voters.remove(node_id);
            next.learners.insert(node_id.clone());
        }
        super::types::ConfigChange::RemoveMember(node_id) => {
            next.voters.remove(node_id);
            next.witnesses.remove(node_id);
            next.learners.remove(node_id);
        }
    }
    debug_assert_eq!(next.config_epoch, next_epoch);
    debug_assert!(!next.config_ref.is_empty());
    next
}
