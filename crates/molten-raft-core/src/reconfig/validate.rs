//! Pure validation rules for Raft §4.1 dynamic single-server membership reconfiguration.

use alloc::collections::BTreeSet;

use super::error::ReconfigError;
use super::state::DynamicMembershipState;
use super::types::ABSOLUTE_MIN_VOTERS;
use super::types::ConfigChange;
use super::types::MAX_DYNAMIC_VOTERS;
use super::types::NodeId;
use crate::denial::refs::validate_identifier;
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

pub(super) fn validate_initial_members(
    voters: impl IntoIterator<Item = NodeId>,
    witnesses: impl IntoIterator<Item = NodeId>,
    learners: impl IntoIterator<Item = NodeId>,
    min_safe_voters: usize,
) -> Result<ValidatedInitialMembers, ReconfigError> {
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

    Ok(ValidatedInitialMembers {
        voters: voter_set,
        witnesses: witness_set,
        learners: learner_set,
    })
}

pub(super) fn validate_change(state: &DynamicMembershipState, change: &ConfigChange) -> Result<(), ReconfigError> {
    match change {
        ConfigChange::AddLearner(node_id) => {
            if let Some(role) = state.role_of(node_id) {
                return Err(ReconfigError::AlreadyMember {
                    node_id: node_id.clone(),
                    role,
                });
            }
            if state.learners().len() >= MAX_STATIC_LEARNERS {
                return Err(ReconfigError::LearnerLimitExceeded {
                    max_learners: MAX_STATIC_LEARNERS,
                });
            }
            Ok(())
        }
        ConfigChange::PromoteVoter(node_id) => match state.role_of(node_id) {
            None => Err(ReconfigError::UnknownMember(node_id.clone())),
            Some(MemberRole::Learner) => {
                if state.require_learner_caught_up() && !state.learner_tracker().is_caught_up(node_id) {
                    return Err(ReconfigError::LearnerNotCaughtUp(node_id.clone()));
                }
                if state.voting_count() >= MAX_DYNAMIC_VOTERS {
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
        ConfigChange::DemoteToLearner(node_id) => match state.role_of(node_id) {
            None => Err(ReconfigError::UnknownMember(node_id.clone())),
            Some(MemberRole::Voter) => {
                if state.voters().len() <= 1 {
                    return Err(ReconfigError::NoEligibleLeaderWouldRemain);
                }
                if state.voting_count().saturating_sub(1) < state.min_safe_voters() {
                    return Err(ReconfigError::QuorumWouldDropBelowMinimum {
                        current_voters: state.voting_count(),
                        min_voters: state.min_safe_voters(),
                    });
                }
                if state.learners().len() >= MAX_STATIC_LEARNERS {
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
        ConfigChange::RemoveMember(node_id) => match state.role_of(node_id) {
            None => Err(ReconfigError::UnknownMember(node_id.clone())),
            Some(MemberRole::Learner) => Ok(()),
            Some(MemberRole::Voter) => {
                if state.voters().len() <= 1 {
                    return Err(ReconfigError::NoEligibleLeaderWouldRemain);
                }
                if state.voting_count().saturating_sub(1) < state.min_safe_voters() {
                    return Err(ReconfigError::QuorumWouldDropBelowMinimum {
                        current_voters: state.voting_count(),
                        min_voters: state.min_safe_voters(),
                    });
                }
                Ok(())
            }
            Some(MemberRole::Witness) => {
                if state.voting_count().saturating_sub(1) < state.min_safe_voters() {
                    return Err(ReconfigError::QuorumWouldDropBelowMinimum {
                        current_voters: state.voting_count(),
                        min_voters: state.min_safe_voters(),
                    });
                }
                Ok(())
            }
        },
    }
}
