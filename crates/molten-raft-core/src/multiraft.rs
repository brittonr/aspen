//! Deterministic Multi-Raft group routing for Aspen (`#![no_std]` + `alloc`).
//!
//! Multiplexes multiple independent Raft consensus groups (`ControlPlane`, `Vault`, `Schedules`,
//! `Dataspace`, `KilnFleet`, `Custom(u64)`) on a single node without cross-group term, log, vote,
//! or membership bleed. Every routed peer envelope is verified against the target group's
//! `group_binding_ref` before stepping.

use alloc::collections::BTreeMap;

use crate::denial::ReplicaError;
use crate::identity::ReplicaIdentity;
use crate::model::ReplicaEffect;
use crate::model::ReplicaEvent;
use crate::model::ReplicaRole;
use crate::model::ReplicaState;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::reconfig::ConfigChange;
use crate::reconfig::DynamicMembershipState;
use crate::reconfig::MembershipTransition;
use crate::reconfig::PendingConfigChange;
use crate::reconfig::ReconfigError;
use crate::transition::apply_replica_event;

/// Static bound on simultaneously hosted Raft consensus groups per [`MultiRaftRouter`].
pub const MAX_MULTIRAFT_GROUPS: usize = 64;

/// Stable consensus group selector for Aspen's Multi-Raft router.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MultiRaftGroupId {
    ControlPlane,
    Vault,
    Schedules,
    Dataspace,
    KilnFleet,
    Custom(u64),
}

impl MultiRaftGroupId {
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
                _ => String::new(),
            },
        }
    }
}

impl core::fmt::Display for MultiRaftGroupId {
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

/// Compact read-only summary of one hosted consensus group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiRaftGroupSummary {
    pub group_id: MultiRaftGroupId,
    pub group_binding_ref: String,
    pub node_id: String,
    pub role: ReplicaRole,
    pub current_term: u64,
    pub commit_index: u64,
    pub last_log_index: u64,
    pub config_epoch: u64,
}

/// One hosted group's isolated Raft state and optional §4.1 dynamic membership tracker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiRaftGroupEntry {
    pub group_id: MultiRaftGroupId,
    pub state: ReplicaState,
    pub dynamic_membership: Option<DynamicMembershipState>,
}

impl MultiRaftGroupEntry {
    pub fn summary(&self) -> MultiRaftGroupSummary {
        let last_log_index = self.state.log.last().map_or_else(
            || self.state.snapshot.as_ref().map_or(0, |snap| snap.last_included_index),
            |entry| entry.index,
        );
        let config_epoch = self
            .dynamic_membership
            .as_ref()
            .map_or(self.state.membership.config_epoch, DynamicMembershipState::config_epoch);
        MultiRaftGroupSummary {
            group_id: self.group_id,
            group_binding_ref: self.state.profile.group_binding_ref.clone(),
            node_id: self.state.node_id.clone(),
            role: self.state.role,
            current_term: self.state.current_term,
            commit_index: self.state.commit_index,
            last_log_index,
            config_epoch,
        }
    }
}

/// Tagged output emitted when [`MultiRaftRouter::route_event`] steps one consensus group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiRaftStepOutput {
    pub group_id: MultiRaftGroupId,
    pub effects: Vec<ReplicaEffect>,
    pub summary: MultiRaftGroupSummary,
}

/// Typed errors returned by [`MultiRaftRouter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MultiRaftError {
    DuplicateGroup(MultiRaftGroupId),
    DuplicateGroupBindingRef {
        group_id: MultiRaftGroupId,
        existing_group: MultiRaftGroupId,
        group_binding_ref: String,
    },
    UnknownGroup(MultiRaftGroupId),
    GroupBindingMismatch {
        group_id: MultiRaftGroupId,
        expected_binding_ref: String,
        actual_binding_ref: String,
    },
    MaxGroupsExceeded {
        max_groups: usize,
    },
    DynamicMembershipUnavailable(MultiRaftGroupId),
    Replica(ReplicaError),
    Reconfig(ReconfigError),
}

impl core::fmt::Display for MultiRaftError {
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
            Self::DynamicMembershipUnavailable(group_id) => {
                write!(formatter, "Multi-Raft group `{group_id}` has no dynamic membership tracker attached")
            }
            Self::Replica(err) => write!(formatter, "Multi-Raft replica error: {err}"),
            Self::Reconfig(err) => write!(formatter, "Multi-Raft reconfig error: {err}"),
        }
    }
}

impl core::error::Error for MultiRaftError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Replica(err) => Some(err),
            Self::Reconfig(err) => Some(err),
            _ => None,
        }
    }
}

impl From<ReplicaError> for MultiRaftError {
    fn from(error: ReplicaError) -> Self {
        Self::Replica(error)
    }
}

impl From<ReconfigError> for MultiRaftError {
    fn from(error: ReconfigError) -> Self {
        Self::Reconfig(error)
    }
}

/// Deterministic `#![no_std]` router multiplexing multiple independent Raft groups.
///
/// Guarantees:
/// - Strict isolation of `group_binding_ref` across all registered groups (no two groups may share
///   a binding ref, and any peer envelope whose `group_binding_ref` does not match the target group
///   is rejected before stepping).
/// - Strict isolation of terms, logs, commit indices, votes, and §4.1 reconfiguration states across
///   groups.
/// - Deterministic canonical ordering via `BTreeMap`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiRaftRouter {
    groups: BTreeMap<MultiRaftGroupId, MultiRaftGroupEntry>,
    binding_index: BTreeMap<String, MultiRaftGroupId>,
}

impl MultiRaftRouter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of currently hosted consensus groups.
    pub fn group_count(&self) -> usize {
        self.groups.len()
    }

    /// Sorted list of all registered [`MultiRaftGroupId`]s.
    pub fn group_ids(&self) -> Vec<MultiRaftGroupId> {
        self.groups.keys().copied().collect()
    }

    /// Register an independent consensus group with its initial [`ReplicaState`] and optional
    /// [`DynamicMembershipState`].
    pub fn register_group(
        &mut self,
        group_id: MultiRaftGroupId,
        state: ReplicaState,
        dynamic_membership: Option<DynamicMembershipState>,
    ) -> Result<(), MultiRaftError> {
        if self.groups.contains_key(&group_id) {
            return Err(MultiRaftError::DuplicateGroup(group_id));
        }
        if self.groups.len() >= MAX_MULTIRAFT_GROUPS {
            return Err(MultiRaftError::MaxGroupsExceeded {
                max_groups: MAX_MULTIRAFT_GROUPS,
            });
        }
        let binding_ref = state.profile.group_binding_ref.clone();
        if let Some(&existing_group) = self.binding_index.get(&binding_ref) {
            return Err(MultiRaftError::DuplicateGroupBindingRef {
                group_id,
                existing_group,
                group_binding_ref: binding_ref,
            });
        }
        self.binding_index.insert(binding_ref, group_id);
        self.groups.insert(group_id, MultiRaftGroupEntry {
            group_id,
            state,
            dynamic_membership,
        });
        Ok(())
    }

    /// Remove a consensus group from the router.
    pub fn unregister_group(&mut self, group_id: MultiRaftGroupId) -> Result<MultiRaftGroupEntry, MultiRaftError> {
        let entry = self.groups.remove(&group_id).ok_or(MultiRaftError::UnknownGroup(group_id))?;
        self.binding_index.remove(&entry.state.profile.group_binding_ref);
        Ok(entry)
    }

    /// Resolve a [`MultiRaftGroupId`] by its canonical `group_binding_ref`.
    pub fn group_id_for_binding(&self, group_binding_ref: &str) -> Option<MultiRaftGroupId> {
        self.binding_index.get(group_binding_ref).copied()
    }

    /// Borrow the isolated [`ReplicaState`] for `group_id`.
    pub fn group_state(&self, group_id: MultiRaftGroupId) -> Option<&ReplicaState> {
        self.groups.get(&group_id).map(|entry| &entry.state)
    }

    /// Borrow the §4.1 [`DynamicMembershipState`] for `group_id`, if attached.
    pub fn group_membership(&self, group_id: MultiRaftGroupId) -> Option<&DynamicMembershipState> {
        self.groups.get(&group_id).and_then(|entry| entry.dynamic_membership.as_ref())
    }

    /// Route one [`ReplicaEvent`] strictly to `group_id`, verifying binding isolation before
    /// stepping. No other group's state is mutated.
    pub fn route_event(
        &mut self,
        group_id: MultiRaftGroupId,
        event: ReplicaEvent,
        identity: &impl ReplicaIdentity,
    ) -> Result<MultiRaftStepOutput, MultiRaftError> {
        let entry = self.groups.get_mut(&group_id).ok_or(MultiRaftError::UnknownGroup(group_id))?;
        if let ReplicaEvent::Message { ref envelope } = event
            && envelope.group_binding_ref != entry.state.profile.group_binding_ref
        {
            return Err(MultiRaftError::GroupBindingMismatch {
                group_id,
                expected_binding_ref: entry.state.profile.group_binding_ref.clone(),
                actual_binding_ref: envelope.group_binding_ref.clone(),
            });
        }
        let outcome = apply_replica_event(&entry.state, event, identity)?;
        entry.state = outcome.next;
        Ok(MultiRaftStepOutput {
            group_id,
            effects: outcome.effects,
            summary: entry.summary(),
        })
    }

    /// Route an incoming [`ReplicaEvent::Message`] automatically by its envelope's
    /// `group_binding_ref`, guaranteeing zero cross-group misdelivery.
    pub fn route_envelope(
        &mut self,
        envelope: crate::model::ReplicaMessageEnvelope,
        identity: &impl ReplicaIdentity,
    ) -> Result<MultiRaftStepOutput, MultiRaftError> {
        let group_id = self.group_id_for_binding(&envelope.group_binding_ref).ok_or_else(|| {
            MultiRaftError::GroupBindingMismatch {
                group_id: MultiRaftGroupId::Custom(0),
                expected_binding_ref: String::from("<registered-group>"),
                actual_binding_ref: envelope.group_binding_ref.clone(),
            }
        })?;
        self.route_event(group_id, ReplicaEvent::Message { envelope }, identity)
    }

    /// Propose a §4.1 single-server membership change strictly inside `group_id`.
    pub fn propose_config_change(
        &mut self,
        group_id: MultiRaftGroupId,
        log_index: u64,
        term: u64,
        change: ConfigChange,
    ) -> Result<MembershipTransition, MultiRaftError> {
        let entry = self.groups.get_mut(&group_id).ok_or(MultiRaftError::UnknownGroup(group_id))?;
        let membership =
            entry.dynamic_membership.as_mut().ok_or(MultiRaftError::DynamicMembershipUnavailable(group_id))?;
        Ok(membership.propose(log_index, term, change)?)
    }

    /// Commit a pending §4.1 configuration change strictly inside `group_id`.
    pub fn commit_config_change(
        &mut self,
        group_id: MultiRaftGroupId,
        commit_index: u64,
    ) -> Result<Option<PendingConfigChange>, MultiRaftError> {
        let entry = self.groups.get_mut(&group_id).ok_or(MultiRaftError::UnknownGroup(group_id))?;
        let membership =
            entry.dynamic_membership.as_mut().ok_or(MultiRaftError::DynamicMembershipUnavailable(group_id))?;
        Ok(membership.commit(commit_index)?)
    }

    /// Snapshot deterministic summaries of every hosted group.
    pub fn summaries(&self) -> BTreeMap<MultiRaftGroupId, MultiRaftGroupSummary> {
        self.groups.iter().map(|(&id, entry)| (id, entry.summary())).collect()
    }
}
