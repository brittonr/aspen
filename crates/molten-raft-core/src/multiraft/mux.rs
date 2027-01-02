//! Deterministic `#![no_std]` router multiplexing multiple independent Raft groups by
//! `(group_id, profile_id, generation)` with strict cross-group and cross-profile isolation.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

use crate::identity::ReplicaIdentity;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Deterministic `#![no_std]` router multiplexing multiple independent Raft groups.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupRouter {
    groups: alloc::collections::BTreeMap<super::types::ConsensusGroupId, super::types::GroupEntry>,
    binding_index: alloc::collections::BTreeMap<String, super::types::ConsensusGroupId>,
}

impl GroupRouter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn group_count(&self) -> u32 {
        crate::model::count_u32(self.groups.keys())
    }

    pub fn group_ids(&self) -> Vec<super::types::ConsensusGroupId> {
        self.groups.keys().copied().collect()
    }

    /// Register an independent consensus group deriving its [`super::types::GroupRoutingKey`]
    /// from `(group_id, state.engine_profile, state.profile.service_generation)`.
    pub fn register_group(
        &mut self,
        group_id: super::types::ConsensusGroupId,
        state: crate::model::ReplicaState,
        dynamic_membership: Option<crate::reconfig::DynamicMembershipState>,
    ) -> Result<(), super::fault::GroupRouterError> {
        let routing_key =
            super::types::GroupRoutingKey::new(group_id, state.engine_profile, state.profile.service_generation)?;
        self.register_scoped_group(routing_key, state, dynamic_membership)
    }

    /// Register an independent consensus group with an explicit
    /// [`super::types::GroupRoutingKey`], rejecting profile, generation, or
    /// static-vs-dynamic mismatches fail-closed.
    pub fn register_scoped_group(
        &mut self,
        routing_key: super::types::GroupRoutingKey,
        state: crate::model::ReplicaState,
        dynamic_membership: Option<crate::reconfig::DynamicMembershipState>,
    ) -> Result<(), super::fault::GroupRouterError> {
        let group_id = routing_key.group_id;
        if self.groups.contains_key(&group_id) {
            return Err(super::fault::GroupRouterError::DuplicateGroup(group_id));
        }
        if self.groups.len() >= super::types::MAX_MULTIRAFT_GROUPS {
            return Err(super::fault::GroupRouterError::MaxGroupsExceeded {
                max_groups: super::types::MAX_MULTIRAFT_GROUPS,
            });
        }
        if routing_key.profile != state.engine_profile {
            return Err(super::fault::GroupRouterError::ProfileMismatch {
                group_id,
                expected_profile: state.engine_profile,
                actual_profile: routing_key.profile,
            });
        }
        if routing_key.generation != state.profile.service_generation {
            return Err(super::fault::GroupRouterError::GenerationMismatch {
                group_id,
                expected_generation: state.profile.service_generation,
                actual_generation: routing_key.generation,
            });
        }
        if routing_key.profile.is_static() && dynamic_membership.is_some() {
            return Err(super::fault::GroupRouterError::StaticProfileForbidsReconfig {
                group_id,
                profile: routing_key.profile,
            });
        }
        let binding_ref = state.profile.group_binding_ref.clone();
        if let Some(&existing_group) = self.binding_index.get(&binding_ref) {
            return Err(super::fault::GroupRouterError::DuplicateGroupBindingRef {
                group_id,
                existing_group,
                group_binding_ref: binding_ref,
            });
        }
        self.binding_index.insert(binding_ref, group_id);
        self.groups.insert(group_id, super::types::GroupEntry {
            group_id,
            routing_key,
            state,
            dynamic_membership,
        });
        debug_assert_eq!(self.groups.len(), self.binding_index.len());
        debug_assert!(self.groups.len() <= super::types::MAX_MULTIRAFT_GROUPS);
        Ok(())
    }

    pub fn unregister_group(
        &mut self,
        group_id: super::types::ConsensusGroupId,
    ) -> Result<super::types::GroupEntry, super::fault::GroupRouterError> {
        let entry = self.groups.remove(&group_id).ok_or(super::fault::GroupRouterError::UnknownGroup(group_id))?;
        self.binding_index.remove(&entry.state.profile.group_binding_ref);
        Ok(entry)
    }

    pub fn group_id_for_binding(&self, group_binding_ref: &str) -> Option<super::types::ConsensusGroupId> {
        self.binding_index.get(group_binding_ref).copied()
    }

    pub fn routing_key(&self, group_id: super::types::ConsensusGroupId) -> Option<super::types::GroupRoutingKey> {
        self.groups.get(&group_id).map(|entry| entry.routing_key)
    }

    pub fn group_state(&self, group_id: super::types::ConsensusGroupId) -> Option<&crate::model::ReplicaState> {
        self.groups.get(&group_id).map(|entry| &entry.state)
    }

    pub fn group_membership(
        &self,
        group_id: super::types::ConsensusGroupId,
    ) -> Option<&crate::reconfig::DynamicMembershipState> {
        self.groups
            .get(&group_id)
            .and_then(|entry| entry.dynamic_membership.as_ref().or(entry.state.dynamic_membership.as_ref()))
    }

    /// Route one [`crate::model::ReplicaEvent`] strictly to `group_id`, verifying binding isolation
    /// before stepping. No other group's state is mutated.
    pub fn route_event(
        &mut self,
        group_id: super::types::ConsensusGroupId,
        event: crate::model::ReplicaEvent,
        identity: &impl ReplicaIdentity,
    ) -> Result<super::types::GroupStepOutput, super::fault::GroupRouterError> {
        let entry = self.groups.get_mut(&group_id).ok_or(super::fault::GroupRouterError::UnknownGroup(group_id))?;
        if let crate::model::ReplicaEvent::Message { ref envelope }
        | crate::model::ReplicaEvent::DynamicMessage { ref envelope, .. } = event
            && envelope.group_binding_ref != entry.state.profile.group_binding_ref
        {
            return Err(super::fault::GroupRouterError::GroupBindingMismatch {
                group_id,
                expected_binding_ref: entry.state.profile.group_binding_ref.clone(),
                actual_binding_ref: envelope.group_binding_ref.clone(),
            });
        }
        let outcome = crate::transition::apply_replica_event(&entry.state, event, identity)?;
        entry.state = outcome.next;
        debug_assert_eq!(entry.group_id, group_id);
        debug_assert_eq!(entry.routing_key.group_id, group_id);
        Ok(super::types::GroupStepOutput {
            group_id,
            routing_key: entry.routing_key,
            effects: outcome.effects,
            summary: entry.summary(),
        })
    }

    /// Route a [`super::types::GroupEnvelope`] verifying `(group_id, profile_id, generation)`
    /// and `group_binding_ref` strictly fail-closed before stepping.
    // r[impl molten.consensus.live_raft_static_voter_counts]
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    pub fn route_scoped_envelope(
        &mut self,
        scoped: super::types::GroupEnvelope,
        identity: &impl ReplicaIdentity,
    ) -> Result<super::types::GroupStepOutput, super::fault::GroupRouterError> {
        let group_id = scoped.routing_key.group_id;
        let entry = self.groups.get(&group_id).ok_or(super::fault::GroupRouterError::UnknownGroup(group_id))?;
        if scoped.routing_key.profile != entry.routing_key.profile {
            return Err(super::fault::GroupRouterError::ProfileMismatch {
                group_id,
                expected_profile: entry.routing_key.profile,
                actual_profile: scoped.routing_key.profile,
            });
        }
        if scoped.routing_key.generation != entry.routing_key.generation
            || scoped.envelope.service_generation != entry.routing_key.generation
        {
            return Err(super::fault::GroupRouterError::GenerationMismatch {
                group_id,
                expected_generation: entry.routing_key.generation,
                actual_generation: scoped.routing_key.generation,
            });
        }
        debug_assert_eq!(scoped.routing_key.profile, entry.routing_key.profile);
        debug_assert_eq!(scoped.envelope.service_generation, entry.routing_key.generation);
        self.route_event(
            group_id,
            crate::model::ReplicaEvent::Message {
                envelope: scoped.envelope,
            },
            identity,
        )
    }

    /// Route an incoming [`crate::model::ReplicaEvent::Message`] automatically by its envelope's
    /// `group_binding_ref`, guaranteeing zero cross-group misdelivery.
    pub fn route_envelope(
        &mut self,
        envelope: crate::model::ReplicaMessageEnvelope,
        identity: &impl ReplicaIdentity,
    ) -> Result<super::types::GroupStepOutput, super::fault::GroupRouterError> {
        let group_id = self.group_id_for_binding(&envelope.group_binding_ref).ok_or_else(|| {
            super::fault::GroupRouterError::GroupBindingMismatch {
                group_id: super::types::ConsensusGroupId::Custom(0),
                expected_binding_ref: String::from("<registered-group>"),
                actual_binding_ref: envelope.group_binding_ref.clone(),
            }
        })?;
        self.route_event(group_id, crate::model::ReplicaEvent::Message { envelope }, identity)
    }

    /// Propose a §4.1 single-server membership change strictly inside a dynamic `group_id`.
    pub fn propose_config_change(
        &mut self,
        group_id: super::types::ConsensusGroupId,
        position: crate::model::LogPosition,
        change: crate::reconfig::ConfigChange,
    ) -> Result<crate::reconfig::MembershipTransition, super::fault::GroupRouterError> {
        let entry = self.groups.get_mut(&group_id).ok_or(super::fault::GroupRouterError::UnknownGroup(group_id))?;
        if entry.routing_key.profile.is_static() {
            return Err(super::fault::GroupRouterError::StaticProfileForbidsReconfig {
                group_id,
                profile: entry.routing_key.profile,
            });
        }
        let membership = entry
            .dynamic_membership
            .as_mut()
            .or(entry.state.dynamic_membership.as_mut())
            .ok_or(super::fault::GroupRouterError::DynamicMembershipUnavailable(group_id))?;
        Ok(membership.propose(position, change)?)
    }

    /// Commit a pending §4.1 configuration change strictly inside a dynamic `group_id`.
    pub fn commit_config_change(
        &mut self,
        group_id: super::types::ConsensusGroupId,
        commit_index: u64,
    ) -> Result<Option<crate::reconfig::PendingConfigChange>, super::fault::GroupRouterError> {
        let entry = self.groups.get_mut(&group_id).ok_or(super::fault::GroupRouterError::UnknownGroup(group_id))?;
        if entry.routing_key.profile.is_static() {
            return Err(super::fault::GroupRouterError::StaticProfileForbidsReconfig {
                group_id,
                profile: entry.routing_key.profile,
            });
        }
        let membership = entry
            .dynamic_membership
            .as_mut()
            .or(entry.state.dynamic_membership.as_mut())
            .ok_or(super::fault::GroupRouterError::DynamicMembershipUnavailable(group_id))?;
        Ok(membership.commit(commit_index)?)
    }

    pub fn summaries(
        &self,
    ) -> alloc::collections::BTreeMap<super::types::ConsensusGroupId, super::types::GroupSummary> {
        self.groups.iter().map(|(&id, entry)| (id, entry.summary())).collect()
    }
}
