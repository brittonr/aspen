//! Multi-Raft group identifiers, `(group_id, profile_id, generation)` routing keys, and
//! group-scoped envelopes (`#![no_std]` + `alloc`).
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Static bound on simultaneously hosted Raft consensus groups per [`super::GroupRouter`].
pub const MAX_MULTIRAFT_GROUPS: usize = 64;

/// Stable consensus group selector for Aspen's Multi-Raft router.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum ConsensusGroupId {
    ControlPlane,
    Vault,
    Schedules,
    Dataspace,
    KilnFleet,
    Custom(u64),
}

impl ConsensusGroupId {
    /// Well-known built-in group name, or `None` for [`Self::Custom`].
    pub const fn well_known_name(self) -> Option<&'static str> {
        match self {
            Self::ControlPlane => Some("control-plane"),
            Self::Vault => Some("vault"),
            Self::Schedules => Some("schedules"),
            Self::Dataspace => Some("dataspace"),
            Self::KilnFleet => Some("kiln-fleet"),
            Self::Custom(_) => None,
        }
    }

    /// Canonical string label for logs, metrics, and binding checks.
    pub fn as_label(self) -> String {
        match self.well_known_name() {
            Some(name) => name.to_owned(),
            None => match self {
                Self::Custom(id) => format!("custom:{id}"),
                Self::ControlPlane | Self::Vault | Self::Schedules | Self::Dataspace | Self::KilnFleet => String::new(),
            },
        }
    }
}

impl core::fmt::Display for ConsensusGroupId {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ControlPlane => formatter.write_str("control-plane"),
            Self::Vault => formatter.write_str("vault"),
            Self::Schedules => formatter.write_str("schedules"),
            Self::Dataspace => formatter.write_str("dataspace"),
            Self::KilnFleet => formatter.write_str("kiln-fleet"),
            Self::Custom(id) => write!(formatter, "custom:{id}"),
        }
    }
}

/// Canonical Multi-Raft multiplexing key `(group_id, profile_id, generation)` for isolating Raft
/// groups over `IrohPeerMesh` (`molten/mesh-pool/2`) and namespaced Redb tables.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupRoutingKey {
    pub group_id: ConsensusGroupId,
    pub profile: crate::model::EngineProfile,
    pub generation: u64,
}

impl GroupRoutingKey {
    /// Construct a validated routing key requiring a positive `generation`.
    pub fn new(
        group_id: ConsensusGroupId,
        profile: crate::model::EngineProfile,
        generation: u64,
    ) -> Result<Self, super::GroupRouterError> {
        if generation == 0 {
            return Err(super::GroupRouterError::InvalidGeneration { group_id });
        }
        Ok(Self {
            group_id,
            profile,
            generation,
        })
    }

    /// Parse a routing key from a wire `profile_id`, denying unregistered profiles fail-closed.
    pub fn from_profile_id(
        group_id: ConsensusGroupId,
        profile_id: &str,
        generation: u64,
    ) -> Result<Self, super::GroupRouterError> {
        let profile = crate::model::EngineProfile::from_profile_id(profile_id).ok_or_else(|| {
            super::GroupRouterError::UnknownProfile {
                group_id,
                profile_id: profile_id.to_owned(),
            }
        })?;
        Self::new(group_id, profile, generation)
    }

    /// Canonical wire profile identifier (`live-raft-static-v1`, `live-raft-static-5-v1`, or
    /// `live-raft-dynamic-v1`).
    pub const fn profile_id(self) -> &'static str {
        self.profile.as_str()
    }

    /// Deterministic namespaced Redb table prefix scoped strictly to `(group_id, profile_id,
    /// generation)`.
    pub fn redb_table_namespace(self) -> String {
        format!("raft:{}:{}:g{}", self.group_id, self.profile.as_str(), self.generation)
    }
}

/// Group-scoped Multi-Raft envelope binding a canonical [`crate::model::ReplicaMessageEnvelope`] to
/// its [`GroupRoutingKey`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupEnvelope {
    pub routing_key: GroupRoutingKey,
    pub envelope: crate::model::ReplicaMessageEnvelope,
}

/// Compact read-only summary of one hosted consensus group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupSummary {
    pub group_id: ConsensusGroupId,
    pub routing_key: GroupRoutingKey,
    pub group_binding_ref: String,
    pub node_id: String,
    pub role: crate::model::ReplicaRole,
    pub current_term: u64,
    pub commit_index: u64,
    pub last_log_index: u64,
    pub config_epoch: u64,
    pub config_ref: String,
}

/// One hosted group's isolated Raft state and optional §4.1 dynamic membership tracker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupEntry {
    pub group_id: ConsensusGroupId,
    pub routing_key: GroupRoutingKey,
    pub state: crate::model::ReplicaState,
    pub dynamic_membership: Option<crate::reconfig::DynamicMembershipState>,
}

impl GroupEntry {
    pub fn summary(&self) -> GroupSummary {
        let last_log_index = self.state.log.last().map_or_else(
            || self.state.snapshot.as_ref().map_or(0, |snap| snap.last_included_index),
            |entry| entry.index,
        );
        let config_epoch = self
            .dynamic_membership
            .as_ref()
            .or(self.state.dynamic_membership.as_ref())
            .map_or(self.state.membership.config_epoch, crate::reconfig::DynamicMembershipState::config_epoch);
        let config_ref = self
            .dynamic_membership
            .as_ref()
            .or(self.state.dynamic_membership.as_ref())
            .map_or_else(|| self.state.membership.membership_ref.clone(), |dynamic| dynamic.config_ref().to_owned());
        debug_assert_eq!(self.group_id, self.routing_key.group_id);
        debug_assert!(!config_ref.is_empty());
        GroupSummary {
            group_id: self.group_id,
            routing_key: self.routing_key,
            group_binding_ref: self.state.profile.group_binding_ref.clone(),
            node_id: self.state.node_id.clone(),
            role: self.state.role,
            current_term: self.state.current_term,
            commit_index: self.state.commit_index,
            last_log_index,
            config_epoch,
            config_ref,
        }
    }
}

/// Tagged output emitted when [`super::GroupRouter::route_event`] steps one consensus group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupStepOutput {
    pub group_id: ConsensusGroupId,
    pub routing_key: GroupRoutingKey,
    pub effects: Vec<crate::model::ReplicaEffect>,
    pub summary: GroupSummary,
}
