//! Deterministic `#![no_std]` router multiplexing multiple independent Raft groups by
//! `(group_id, profile_id, generation)` with strict cross-group and cross-profile isolation.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

use alloc::collections::BTreeMap;

use super::error::MultiRaftError;
use super::types::MAX_MULTIRAFT_GROUPS;
use super::types::MultiRaftEnvelope;
use super::types::MultiRaftGroupEntry;
use super::types::MultiRaftGroupId;
use super::types::MultiRaftGroupSummary;
use super::types::MultiRaftRoutingKey;
use super::types::MultiRaftStepOutput;
use crate::identity::ReplicaIdentity;
use crate::model::ReplicaEvent;
use crate::model::ReplicaMessageEnvelope;
use crate::model::ReplicaState;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::reconfig::ConfigChange;
use crate::reconfig::DynamicMembershipState;
use crate::reconfig::MembershipTransition;
use crate::reconfig::PendingConfigChange;
use crate::transition::apply_replica_event;

/// Deterministic `#![no_std]` router multiplexing multiple independent Raft groups.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiRaftRouter {
    groups: BTreeMap<MultiRaftGroupId, MultiRaftGroupEntry>,
    binding_index: BTreeMap<String, MultiRaftGroupId>,
}

impl MultiRaftRouter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn group_count(&self) -> u32 {
        crate::model::count_u32(self.groups.keys())
    }

    pub fn group_ids(&self) -> Vec<MultiRaftGroupId> {
        self.groups.keys().copied().collect()
    }

    /// Register an independent consensus group deriving its [`MultiRaftRoutingKey`] from
    /// `(group_id, state.engine_profile, state.profile.service_generation)`.
    pub fn register_group(
        &mut self,
        group_id: MultiRaftGroupId,
        state: ReplicaState,
        dynamic_membership: Option<DynamicMembershipState>,
    ) -> Result<(), MultiRaftError> {
        let routing_key = MultiRaftRoutingKey::new(group_id, state.engine_profile, state.profile.service_generation)?;
        self.register_scoped_group(routing_key, state, dynamic_membership)
    }

    /// Register an independent consensus group with an explicit [`MultiRaftRoutingKey`],
    /// rejecting profile, generation, or static-vs-dynamic mismatches fail-closed.
    pub fn register_scoped_group(
        &mut self,
        routing_key: MultiRaftRoutingKey,
        state: ReplicaState,
        dynamic_membership: Option<DynamicMembershipState>,
    ) -> Result<(), MultiRaftError> {
        let group_id = routing_key.group_id;
        if self.groups.contains_key(&group_id) {
            return Err(MultiRaftError::DuplicateGroup(group_id));
        }
        if self.groups.len() >= MAX_MULTIRAFT_GROUPS {
            return Err(MultiRaftError::MaxGroupsExceeded {
                max_groups: MAX_MULTIRAFT_GROUPS,
            });
        }
        if routing_key.profile != state.engine_profile {
            return Err(MultiRaftError::ProfileMismatch {
                group_id,
                expected_profile: state.engine_profile,
                actual_profile: routing_key.profile,
            });
        }
        if routing_key.generation != state.profile.service_generation {
            return Err(MultiRaftError::GenerationMismatch {
                group_id,
                expected_generation: state.profile.service_generation,
                actual_generation: routing_key.generation,
            });
        }
        if routing_key.profile.is_static() && dynamic_membership.is_some() {
            return Err(MultiRaftError::StaticProfileForbidsReconfig {
                group_id,
                profile: routing_key.profile,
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
            routing_key,
            state,
            dynamic_membership,
        });
        Ok(())
    }

    pub fn unregister_group(&mut self, group_id: MultiRaftGroupId) -> Result<MultiRaftGroupEntry, MultiRaftError> {
        let entry = self.groups.remove(&group_id).ok_or(MultiRaftError::UnknownGroup(group_id))?;
        self.binding_index.remove(&entry.state.profile.group_binding_ref);
        Ok(entry)
    }

    pub fn group_id_for_binding(&self, group_binding_ref: &str) -> Option<MultiRaftGroupId> {
        self.binding_index.get(group_binding_ref).copied()
    }

    pub fn routing_key(&self, group_id: MultiRaftGroupId) -> Option<MultiRaftRoutingKey> {
        self.groups.get(&group_id).map(|entry| entry.routing_key)
    }

    pub fn group_state(&self, group_id: MultiRaftGroupId) -> Option<&ReplicaState> {
        self.groups.get(&group_id).map(|entry| &entry.state)
    }

    pub fn group_membership(&self, group_id: MultiRaftGroupId) -> Option<&DynamicMembershipState> {
        self.groups
            .get(&group_id)
            .and_then(|entry| entry.dynamic_membership.as_ref().or(entry.state.dynamic_membership.as_ref()))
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
        if let ReplicaEvent::Message { ref envelope } | ReplicaEvent::DynamicMessage { ref envelope, .. } = event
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
            routing_key: entry.routing_key,
            effects: outcome.effects,
            summary: entry.summary(),
        })
    }

    /// Route a [`MultiRaftEnvelope`] verifying `(group_id, profile_id, generation)` and
    /// `group_binding_ref` strictly fail-closed before stepping.
    // r[impl molten.consensus.live_raft_static_voter_counts]
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    pub fn route_scoped_envelope(
        &mut self,
        scoped: MultiRaftEnvelope,
        identity: &impl ReplicaIdentity,
    ) -> Result<MultiRaftStepOutput, MultiRaftError> {
        let group_id = scoped.routing_key.group_id;
        let entry = self.groups.get(&group_id).ok_or(MultiRaftError::UnknownGroup(group_id))?;
        if scoped.routing_key.profile != entry.routing_key.profile {
            return Err(MultiRaftError::ProfileMismatch {
                group_id,
                expected_profile: entry.routing_key.profile,
                actual_profile: scoped.routing_key.profile,
            });
        }
        if scoped.routing_key.generation != entry.routing_key.generation
            || scoped.envelope.service_generation != entry.routing_key.generation
        {
            return Err(MultiRaftError::GenerationMismatch {
                group_id,
                expected_generation: entry.routing_key.generation,
                actual_generation: scoped.routing_key.generation,
            });
        }
        self.route_event(
            group_id,
            ReplicaEvent::Message {
                envelope: scoped.envelope,
            },
            identity,
        )
    }

    /// Route an incoming [`ReplicaEvent::Message`] automatically by its envelope's
    /// `group_binding_ref`, guaranteeing zero cross-group misdelivery.
    pub fn route_envelope(
        &mut self,
        envelope: ReplicaMessageEnvelope,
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

    /// Propose a §4.1 single-server membership change strictly inside a dynamic `group_id`.
    pub fn propose_config_change(
        &mut self,
        group_id: MultiRaftGroupId,
        log_index: u64,
        term: u64,
        change: ConfigChange,
    ) -> Result<MembershipTransition, MultiRaftError> {
        let entry = self.groups.get_mut(&group_id).ok_or(MultiRaftError::UnknownGroup(group_id))?;
        if entry.routing_key.profile.is_static() {
            return Err(MultiRaftError::StaticProfileForbidsReconfig {
                group_id,
                profile: entry.routing_key.profile,
            });
        }
        let membership = entry
            .dynamic_membership
            .as_mut()
            .or(entry.state.dynamic_membership.as_mut())
            .ok_or(MultiRaftError::DynamicMembershipUnavailable(group_id))?;
        Ok(membership.propose(log_index, term, change)?)
    }

    /// Commit a pending §4.1 configuration change strictly inside a dynamic `group_id`.
    pub fn commit_config_change(
        &mut self,
        group_id: MultiRaftGroupId,
        commit_index: u64,
    ) -> Result<Option<PendingConfigChange>, MultiRaftError> {
        let entry = self.groups.get_mut(&group_id).ok_or(MultiRaftError::UnknownGroup(group_id))?;
        if entry.routing_key.profile.is_static() {
            return Err(MultiRaftError::StaticProfileForbidsReconfig {
                group_id,
                profile: entry.routing_key.profile,
            });
        }
        let membership = entry
            .dynamic_membership
            .as_mut()
            .or(entry.state.dynamic_membership.as_mut())
            .ok_or(MultiRaftError::DynamicMembershipUnavailable(group_id))?;
        Ok(membership.commit(commit_index)?)
    }

    pub fn summaries(&self) -> BTreeMap<MultiRaftGroupId, MultiRaftGroupSummary> {
        self.groups.iter().map(|(&id, entry)| (id, entry.summary())).collect()
    }
}
