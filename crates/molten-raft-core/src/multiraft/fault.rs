//! Typed refusal errors returned by [`super::GroupRouter`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Typed errors returned by [`super::GroupRouter`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GroupRouterError {
    DuplicateGroup(super::types::ConsensusGroupId),
    DuplicateGroupBindingRef {
        group_id: super::types::ConsensusGroupId,
        existing_group: super::types::ConsensusGroupId,
        group_binding_ref: String,
    },
    UnknownGroup(super::types::ConsensusGroupId),
    InvalidGeneration {
        group_id: super::types::ConsensusGroupId,
    },
    UnknownProfile {
        group_id: super::types::ConsensusGroupId,
        profile_id: String,
    },
    ProfileMismatch {
        group_id: super::types::ConsensusGroupId,
        expected_profile: crate::model::EngineProfile,
        actual_profile: crate::model::EngineProfile,
    },
    GenerationMismatch {
        group_id: super::types::ConsensusGroupId,
        expected_generation: u64,
        actual_generation: u64,
    },
    GroupBindingMismatch {
        group_id: super::types::ConsensusGroupId,
        expected_binding_ref: String,
        actual_binding_ref: String,
    },
    MaxGroupsExceeded {
        max_groups: usize,
    },
    StaticProfileForbidsReconfig {
        group_id: super::types::ConsensusGroupId,
        profile: crate::model::EngineProfile,
    },
    DynamicMembershipUnavailable(super::types::ConsensusGroupId),
    Replica(crate::denial::ReplicaError),
    Reconfig(crate::reconfig::ReconfigError),
}

impl core::fmt::Display for GroupRouterError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::DuplicateGroup(group_id) => write!(formatter, "Multi-Raft group `{group_id}` is already registered"),
            Self::DuplicateGroupBindingRef {
                group_id,
                existing_group,
                group_binding_ref,
            } => write!(
                formatter,
                "Multi-Raft group `{group_id}` reuses group_binding_ref `{group_binding_ref}` already bound to `{existing_group}`"
            ),
            Self::UnknownGroup(group_id) => write!(formatter, "Multi-Raft group `{group_id}` is not registered"),
            Self::InvalidGeneration { group_id } => {
                write!(formatter, "Multi-Raft group `{group_id}` requires a positive generation")
            }
            Self::UnknownProfile { group_id, profile_id } => {
                write!(formatter, "Multi-Raft group `{group_id}` rejected unregistered profile `{profile_id}`")
            }
            Self::ProfileMismatch {
                group_id,
                expected_profile,
                actual_profile,
            } => write!(
                formatter,
                "substituted group binding for `{group_id}`: expected profile `{expected_profile}`, got `{actual_profile}`"
            ),
            Self::GenerationMismatch {
                group_id,
                expected_generation,
                actual_generation,
            } => write!(
                formatter,
                "stale generation rejected for `{group_id}`: expected {expected_generation}, got {actual_generation}"
            ),
            Self::GroupBindingMismatch {
                group_id,
                expected_binding_ref,
                actual_binding_ref,
            } => write!(
                formatter,
                "cross-group envelope rejected for `{group_id}`: expected binding `{expected_binding_ref}`, got `{actual_binding_ref}`"
            ),
            Self::MaxGroupsExceeded { max_groups } => {
                write!(formatter, "Multi-Raft router group count exceeds maximum bound {max_groups}")
            }
            Self::StaticProfileForbidsReconfig { group_id, profile } => write!(
                formatter,
                "Multi-Raft group `{group_id}` uses static profile `{profile}` and forbids dynamic reconfiguration"
            ),
            Self::DynamicMembershipUnavailable(group_id) => {
                write!(formatter, "Multi-Raft group `{group_id}` has no dynamic membership tracker attached")
            }
            Self::Replica(err) => write!(formatter, "Multi-Raft replica error: {err}"),
            Self::Reconfig(err) => write!(formatter, "Multi-Raft reconfig error: {err}"),
        }
    }
}

impl core::error::Error for GroupRouterError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Replica(err) => Some(err),
            Self::Reconfig(err) => Some(err),
            Self::DuplicateGroup(_)
            | Self::DuplicateGroupBindingRef { .. }
            | Self::UnknownGroup(_)
            | Self::InvalidGeneration { .. }
            | Self::UnknownProfile { .. }
            | Self::ProfileMismatch { .. }
            | Self::GenerationMismatch { .. }
            | Self::GroupBindingMismatch { .. }
            | Self::MaxGroupsExceeded { .. }
            | Self::StaticProfileForbidsReconfig { .. }
            | Self::DynamicMembershipUnavailable(_) => None,
        }
    }
}

impl From<crate::denial::ReplicaError> for GroupRouterError {
    fn from(error: crate::denial::ReplicaError) -> Self {
        Self::Replica(error)
    }
}

impl From<crate::reconfig::ReconfigError> for GroupRouterError {
    fn from(error: crate::reconfig::ReconfigError) -> Self {
        Self::Reconfig(error)
    }
}
