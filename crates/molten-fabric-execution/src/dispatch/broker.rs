//! [`ClusterActorRouter`] state, topology registration, placement, lease renewal, and accessors.

/// Request to renew an actor's active placement lease on its current owner node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeaseRenewalRequest<'a> {
    pub actor_id: &'a str,
    pub node_id: &'a str,
    pub presented_epoch: u64,
    pub now_tick: u64,
}

#[derive(Clone, Debug)]
pub(super) struct NodeLocalReplica {
    pub(super) last_seq: u64,
    pub(super) state_bytes: Vec<u8>,
}

/// Multi-node actor placement router enforcing monotonic epoch fencing, lease-gated
/// deterministic `B -> C -> B` failover, idempotent replay, and automatic quarantine.
pub struct ClusterActorRouter {
    pub(super) lease_span_ticks: u64,
    pub(super) nodes: std::collections::BTreeMap<String, super::types::ClusterNodeState>,
    pub(super) node_arches: std::collections::BTreeMap<String, super::types::NodeArch>,
    pub(super) leases: std::collections::BTreeMap<String, super::types::ActorPlacementLease>,
    pub(super) actor_modules: std::collections::BTreeMap<String, String>,
    pub(super) initial_states: std::collections::BTreeMap<String, Vec<u8>>,
    pub(super) committed_logs: std::collections::BTreeMap<String, Vec<super::types::ActorLogEntry>>,
    pub(super) snapshots: std::collections::BTreeMap<String, super::types::ActorSnapshot>,
    pub(super) portable_snapshots: std::collections::BTreeMap<String, super::wire::PortableActorSnapshotV1>,
    pub(super) migration_receipts: Vec<super::types::CrossIsaMigrationReceiptV1>,
    pub(super) node_replicas: std::collections::BTreeMap<(String, String), NodeLocalReplica>,
    pub(super) applied_commands: std::collections::BTreeMap<(String, String), super::types::ActorInvocationReceipt>,
    pub(super) quarantines: std::collections::BTreeMap<String, super::types::QuarantineReplayCapsule>,
    pub(super) committed_epoch: Option<molten_core::fabric_membership::CommittedEpochToken>,
    pub(super) actor_placements:
        std::collections::BTreeMap<String, molten_core::addressable_actor::CommittedEntityPlacement>,
    pub(super) dormant_actors: std::collections::BTreeSet<String>,
    pub(super) invocation_dedup_records:
        std::collections::BTreeMap<(String, String), super::mesh::ClusterInvocationReceipt>,
    pub(super) uncertain_effects: std::collections::BTreeMap<(String, String), super::mesh::UncertainEffectRecord>,
}

impl ClusterActorRouter {
    /// Creates a new router with a fixed logical lease duration in ticks.
    pub fn new(lease_span_ticks: u64) -> Result<Self, super::fault::ClusterRouterError> {
        if lease_span_ticks == 0 {
            return Err(super::fault::ClusterRouterError::ZeroLeaseDuration);
        }
        let router = Self {
            lease_span_ticks,
            nodes: std::collections::BTreeMap::new(),
            node_arches: std::collections::BTreeMap::new(),
            leases: std::collections::BTreeMap::new(),
            actor_modules: std::collections::BTreeMap::new(),
            initial_states: std::collections::BTreeMap::new(),
            committed_logs: std::collections::BTreeMap::new(),
            snapshots: std::collections::BTreeMap::new(),
            portable_snapshots: std::collections::BTreeMap::new(),
            migration_receipts: Vec::new(),
            node_replicas: std::collections::BTreeMap::new(),
            applied_commands: std::collections::BTreeMap::new(),
            quarantines: std::collections::BTreeMap::new(),
            committed_epoch: None,
            actor_placements: std::collections::BTreeMap::new(),
            dormant_actors: std::collections::BTreeSet::new(),
            invocation_dedup_records: std::collections::BTreeMap::new(),
            uncertain_effects: std::collections::BTreeMap::new(),
        };
        debug_assert!(router.lease_span_ticks > 0);
        debug_assert!(router.nodes.is_empty());
        Ok(router)
    }

    /// Registers a healthy cluster node with default [`NodeArch::X86_64Linux`] metadata.
    pub fn register_node(&mut self, node_id: impl Into<String>) {
        self.register_node_with_arch(node_id, super::types::NodeArch::X86_64Linux);
    }

    /// Registers a healthy cluster node with explicit ISA/OS [`NodeArch`] metadata.
    pub fn register_node_with_arch(&mut self, node_id: impl Into<String>, arch: super::types::NodeArch) {
        let node_id = node_id.into();
        self.nodes.insert(node_id.clone(), super::types::ClusterNodeState::Healthy);
        self.node_arches.insert(node_id, arch);
    }

    /// Returns a registered node's [`NodeArch`] metadata.
    pub fn node_arch(&self, node_id: &str) -> Option<super::types::NodeArch> {
        self.node_arches.get(node_id).copied()
    }

    /// Pins the canonical `module_blake3` digest for a placed actor so cross-ISA migrations
    /// enforce exact module parity fail-closed.
    pub fn pin_actor_module(
        &mut self,
        actor_id: &str,
        module_blake3: impl Into<String>,
    ) -> Result<(), super::fault::ClusterRouterError> {
        self.ensure_not_quarantined(actor_id)?;
        let _ = self.require_lease(actor_id)?;
        let digest = module_blake3.into();
        if !super::digest::is_valid_blake3_ref(&digest) {
            return Err(super::fault::ClusterRouterError::PortableSnapshotInvalid {
                actor_id: actor_id.to_string(),
                reason: "invalid module_blake3 digest format".into(),
            });
        }
        self.actor_modules.insert(actor_id.to_string(), digest);
        Ok(())
    }

    /// Returns the pinned `module_blake3` digest for `actor_id`, if any.
    pub fn actor_module_blake3(&self, actor_id: &str) -> Option<&str> {
        self.actor_modules.get(actor_id).map(String::as_str)
    }

    /// Returns the latest verified [`PortableActorSnapshotV1`] stored for `actor_id`.
    pub fn portable_snapshot(&self, actor_id: &str) -> Option<&super::wire::PortableActorSnapshotV1> {
        self.portable_snapshots.get(actor_id)
    }

    /// Returns all emitted [`CrossIsaMigrationReceiptV1`] records in chronological order.
    pub fn migration_receipts(&self) -> &[super::types::CrossIsaMigrationReceiptV1] {
        &self.migration_receipts
    }

    /// Updates a registered node's operational state (e.g. `Crashed`, `Partitioned`, `Healthy`,
    /// `Draining`).
    pub fn set_node_state(
        &mut self,
        node_id: &str,
        state: super::types::ClusterNodeState,
    ) -> Result<(), super::fault::ClusterRouterError> {
        let Some(entry) = self.nodes.get_mut(node_id) else {
            return Err(super::fault::ClusterRouterError::UnknownNode(node_id.to_string()));
        };
        *entry = state;
        if matches!(state, super::types::ClusterNodeState::Crashed) {
            self.node_replicas.retain(|(node, _), _| node != node_id);
        }
        Ok(())
    }

    /// Returns a node's current state.
    pub fn node_state(&self, node_id: &str) -> Option<super::types::ClusterNodeState> {
        self.nodes.get(node_id).copied()
    }

    /// Places a new addressable actor on `owner_node` at monotonic `placement_epoch = 1`.
    pub fn place_actor(
        &mut self,
        actor_id: impl Into<String>,
        owner_node: impl Into<String>,
        initial_state: Vec<u8>,
        now_tick: u64,
    ) -> Result<super::types::ActorPlacementLease, super::fault::ClusterRouterError> {
        let actor_id = actor_id.into();
        let owner_node = owner_node.into();
        self.require_healthy_node(&owner_node)?;
        if self.leases.contains_key(&actor_id) {
            return Err(super::fault::ClusterRouterError::ActorAlreadyPlaced(actor_id));
        }
        let state_ref = super::digest::blake3_ref(&initial_state);
        let lease = super::digest::build_lease(super::digest::LeaseSpec {
            actor_id: &actor_id,
            owner_node: &owner_node,
            placement_epoch: 1,
            granted_tick: now_tick,
            lease_span_ticks: self.lease_span_ticks,
        });
        self.leases.insert(actor_id.clone(), lease.clone());
        self.initial_states.insert(actor_id.clone(), initial_state.clone());
        self.committed_logs.insert(actor_id.clone(), Vec::new());
        self.snapshots.insert(actor_id.clone(), super::types::ActorSnapshot {
            actor_id: actor_id.clone(),
            last_seq: 0,
            state_bytes: initial_state.clone(),
            state_ref,
        });
        self.node_replicas.insert((owner_node, actor_id), NodeLocalReplica {
            last_seq: 0,
            state_bytes: initial_state,
        });
        debug_assert_eq!(lease.placement_epoch, 1);
        debug_assert!(!lease.fence_digest.is_empty());
        Ok(lease)
    }

    /// Returns the active placement lease for `actor_id`.
    pub fn lease(&self, actor_id: &str) -> Option<&super::types::ActorPlacementLease> {
        self.leases.get(actor_id)
    }

    /// Returns the committed durable log for `actor_id`.
    pub fn committed_log(&self, actor_id: &str) -> Option<&[super::types::ActorLogEntry]> {
        self.committed_logs.get(actor_id).map(Vec::as_slice)
    }

    /// Returns the current durable snapshot for `actor_id`.
    pub fn snapshot(&self, actor_id: &str) -> Option<&super::types::ActorSnapshot> {
        self.snapshots.get(actor_id)
    }

    /// Returns all emitted [`QuarantineReplayCapsule`] records indexed by `actor_id`.
    pub fn quarantines(&self) -> &std::collections::BTreeMap<String, super::types::QuarantineReplayCapsule> {
        &self.quarantines
    }

    /// Returns the currently installed Raft-committed membership epoch token, if any.
    pub fn committed_epoch(&self) -> Option<&molten_core::fabric_membership::CommittedEpochToken> {
        self.committed_epoch.as_ref()
    }

    /// Returns whether `actor_uri` is currently marked dormant awaiting snapshot wake.
    pub fn is_actor_dormant(&self, actor_uri: &str) -> bool {
        self.dormant_actors.contains(actor_uri)
    }

    /// Returns the committed actor placement record for `actor_uri`, if admitted.
    pub fn actor_placement(
        &self,
        actor_uri: &str,
    ) -> Option<&molten_core::addressable_actor::CommittedEntityPlacement> {
        self.actor_placements.get(actor_uri)
    }

    /// Renews an actor's placement lease for the current healthy owner at the exact current epoch.
    pub fn renew_lease(
        &mut self,
        request: LeaseRenewalRequest<'_>,
    ) -> Result<super::types::ActorPlacementLease, super::fault::ClusterRouterError> {
        let LeaseRenewalRequest {
            actor_id,
            node_id,
            presented_epoch,
            now_tick,
        } = request;
        self.ensure_not_quarantined(actor_id)?;
        self.require_healthy_node(node_id)?;
        let current = self.require_lease(actor_id)?.clone();
        super::digest::validate_epoch_and_owner(&current, node_id, presented_epoch)?;
        if current.is_expired_at(now_tick) {
            return Err(super::fault::ClusterRouterError::LeaseExpired {
                actor_id: actor_id.to_string(),
                owner_node: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick,
            });
        }
        let renewed = super::digest::build_lease(super::digest::LeaseSpec {
            actor_id,
            owner_node: node_id,
            placement_epoch: current.placement_epoch,
            granted_tick: now_tick,
            lease_span_ticks: self.lease_span_ticks,
        });
        self.leases.insert(actor_id.to_string(), renewed.clone());
        debug_assert_eq!(renewed.placement_epoch, current.placement_epoch);
        debug_assert_eq!(renewed.owner_node, node_id);
        Ok(renewed)
    }

    pub(super) fn require_healthy_node(&self, node_id: &str) -> Result<(), super::fault::ClusterRouterError> {
        let Some(&state) = self.nodes.get(node_id) else {
            return Err(super::fault::ClusterRouterError::UnknownNode(node_id.to_string()));
        };
        if state != super::types::ClusterNodeState::Healthy {
            return Err(super::fault::ClusterRouterError::NodeUnavailable {
                node_id: node_id.to_string(),
                state,
            });
        }
        Ok(())
    }

    pub(super) fn require_lease(
        &self,
        actor_id: &str,
    ) -> Result<&super::types::ActorPlacementLease, super::fault::ClusterRouterError> {
        self.leases
            .get(actor_id)
            .ok_or_else(|| super::fault::ClusterRouterError::UnknownActor(actor_id.to_string()))
    }

    pub(super) fn ensure_not_quarantined(&self, actor_id: &str) -> Result<(), super::fault::ClusterRouterError> {
        if let Some(capsule) = self.quarantines.get(actor_id) {
            return Err(super::fault::ClusterRouterError::ActorQuarantined {
                actor_id: actor_id.to_string(),
                capsule_ref: capsule.capsule_ref.clone(),
            });
        }
        Ok(())
    }
}
