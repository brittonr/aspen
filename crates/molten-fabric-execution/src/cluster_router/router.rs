//! [`ClusterActorRouter`] state, topology registration, placement, lease renewal, and accessors.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use molten_core::addressable_actor::CommittedActorPlacement;
use molten_core::fabric_membership::CommittedEpochToken;

use super::digest::blake3_ref;
use super::digest::build_lease;
use super::digest::is_valid_blake3_ref;
use super::digest::validate_epoch_and_owner;
use super::error::ClusterRouterError;
use super::mesh::ClusterInvocationReceipt;
use super::mesh::UncertainEffectRecord;
use super::portable::PortableActorSnapshotV1;
use super::types::ActorExecutionReceipt;
use super::types::ActorLogEntry;
use super::types::ActorPlacementLease;
use super::types::ActorSnapshot;
use super::types::ClusterNodeState;
use super::types::CrossIsaMigrationReceiptV1;
use super::types::NodeArch;
use super::types::QuarantineReplayCapsule;

#[derive(Clone, Debug)]
pub(super) struct NodeLocalReplica {
    pub(super) last_seq: u64,
    pub(super) state_bytes: Vec<u8>,
}

/// Multi-node actor placement router enforcing monotonic epoch fencing, lease-gated
/// deterministic `B -> C -> B` failover, idempotent replay, and automatic quarantine.
pub struct ClusterActorRouter {
    pub(super) lease_duration_ticks: u64,
    pub(super) nodes: BTreeMap<String, ClusterNodeState>,
    pub(super) node_arches: BTreeMap<String, NodeArch>,
    pub(super) leases: BTreeMap<String, ActorPlacementLease>,
    pub(super) actor_modules: BTreeMap<String, String>,
    pub(super) initial_states: BTreeMap<String, Vec<u8>>,
    pub(super) committed_logs: BTreeMap<String, Vec<ActorLogEntry>>,
    pub(super) snapshots: BTreeMap<String, ActorSnapshot>,
    pub(super) portable_snapshots: BTreeMap<String, PortableActorSnapshotV1>,
    pub(super) migration_receipts: Vec<CrossIsaMigrationReceiptV1>,
    pub(super) node_replicas: BTreeMap<(String, String), NodeLocalReplica>,
    pub(super) applied_commands: BTreeMap<(String, String), ActorExecutionReceipt>,
    pub(super) quarantines: BTreeMap<String, QuarantineReplayCapsule>,
    pub(super) committed_epoch: Option<CommittedEpochToken>,
    pub(super) actor_placements: BTreeMap<String, CommittedActorPlacement>,
    pub(super) dormant_actors: BTreeSet<String>,
    pub(super) invocation_dedup_records: BTreeMap<(String, String), ClusterInvocationReceipt>,
    pub(super) uncertain_effects: BTreeMap<(String, String), UncertainEffectRecord>,
}

impl ClusterActorRouter {
    /// Creates a new router with a fixed logical lease duration in ticks.
    pub fn new(lease_duration_ticks: u64) -> Result<Self, ClusterRouterError> {
        if lease_duration_ticks == 0 {
            return Err(ClusterRouterError::ZeroLeaseDuration);
        }
        Ok(Self {
            lease_duration_ticks,
            nodes: BTreeMap::new(),
            node_arches: BTreeMap::new(),
            leases: BTreeMap::new(),
            actor_modules: BTreeMap::new(),
            initial_states: BTreeMap::new(),
            committed_logs: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            portable_snapshots: BTreeMap::new(),
            migration_receipts: Vec::new(),
            node_replicas: BTreeMap::new(),
            applied_commands: BTreeMap::new(),
            quarantines: BTreeMap::new(),
            committed_epoch: None,
            actor_placements: BTreeMap::new(),
            dormant_actors: BTreeSet::new(),
            invocation_dedup_records: BTreeMap::new(),
            uncertain_effects: BTreeMap::new(),
        })
    }

    /// Registers a healthy cluster node with default [`NodeArch::X86_64Linux`] metadata.
    pub fn register_node(&mut self, node_id: impl Into<String>) {
        self.register_node_with_arch(node_id, NodeArch::X86_64Linux);
    }

    /// Registers a healthy cluster node with explicit ISA/OS [`NodeArch`] metadata.
    pub fn register_node_with_arch(&mut self, node_id: impl Into<String>, arch: NodeArch) {
        let node_id = node_id.into();
        self.nodes.insert(node_id.clone(), ClusterNodeState::Healthy);
        self.node_arches.insert(node_id, arch);
    }

    /// Returns a registered node's [`NodeArch`] metadata.
    pub fn node_arch(&self, node_id: &str) -> Option<NodeArch> {
        self.node_arches.get(node_id).copied()
    }

    /// Pins the canonical `module_blake3` digest for a placed actor so cross-ISA migrations
    /// enforce exact module parity fail-closed.
    pub fn pin_actor_module(
        &mut self,
        actor_id: &str,
        module_blake3: impl Into<String>,
    ) -> Result<(), ClusterRouterError> {
        self.ensure_not_quarantined(actor_id)?;
        let _ = self.require_lease(actor_id)?;
        let digest = module_blake3.into();
        if !is_valid_blake3_ref(&digest) {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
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
    pub fn portable_snapshot(&self, actor_id: &str) -> Option<&PortableActorSnapshotV1> {
        self.portable_snapshots.get(actor_id)
    }

    /// Returns all emitted [`CrossIsaMigrationReceiptV1`] records in chronological order.
    pub fn migration_receipts(&self) -> &[CrossIsaMigrationReceiptV1] {
        &self.migration_receipts
    }

    /// Updates a registered node's operational state (e.g. `Crashed`, `Partitioned`, `Healthy`,
    /// `Draining`).
    pub fn set_node_state(&mut self, node_id: &str, state: ClusterNodeState) -> Result<(), ClusterRouterError> {
        let Some(entry) = self.nodes.get_mut(node_id) else {
            return Err(ClusterRouterError::UnknownNode(node_id.to_string()));
        };
        *entry = state;
        if matches!(state, ClusterNodeState::Crashed) {
            self.node_replicas.retain(|(node, _), _| node != node_id);
        }
        Ok(())
    }

    /// Returns a node's current state.
    pub fn node_state(&self, node_id: &str) -> Option<ClusterNodeState> {
        self.nodes.get(node_id).copied()
    }

    /// Places a new addressable actor on `owner_node` at monotonic `placement_epoch = 1`.
    pub fn place_actor(
        &mut self,
        actor_id: impl Into<String>,
        owner_node: impl Into<String>,
        initial_state: Vec<u8>,
        now_tick: u64,
    ) -> Result<ActorPlacementLease, ClusterRouterError> {
        let actor_id = actor_id.into();
        let owner_node = owner_node.into();
        self.require_healthy_node(&owner_node)?;
        if self.leases.contains_key(&actor_id) {
            return Err(ClusterRouterError::ActorAlreadyPlaced(actor_id));
        }
        let state_ref = blake3_ref(&initial_state);
        let lease = build_lease(&actor_id, &owner_node, 1, now_tick, self.lease_duration_ticks);
        self.leases.insert(actor_id.clone(), lease.clone());
        self.initial_states.insert(actor_id.clone(), initial_state.clone());
        self.committed_logs.insert(actor_id.clone(), Vec::new());
        self.snapshots.insert(actor_id.clone(), ActorSnapshot {
            actor_id: actor_id.clone(),
            last_seq: 0,
            state_bytes: initial_state.clone(),
            state_ref,
        });
        self.node_replicas.insert((owner_node, actor_id), NodeLocalReplica {
            last_seq: 0,
            state_bytes: initial_state,
        });
        Ok(lease)
    }

    /// Returns the active placement lease for `actor_id`.
    pub fn lease(&self, actor_id: &str) -> Option<&ActorPlacementLease> {
        self.leases.get(actor_id)
    }

    /// Returns the committed durable log for `actor_id`.
    pub fn committed_log(&self, actor_id: &str) -> Option<&[ActorLogEntry]> {
        self.committed_logs.get(actor_id).map(Vec::as_slice)
    }

    /// Returns the current durable snapshot for `actor_id`.
    pub fn snapshot(&self, actor_id: &str) -> Option<&ActorSnapshot> {
        self.snapshots.get(actor_id)
    }

    /// Returns all emitted [`QuarantineReplayCapsule`] records indexed by `actor_id`.
    pub fn quarantines(&self) -> &BTreeMap<String, QuarantineReplayCapsule> {
        &self.quarantines
    }

    /// Returns the currently installed Raft-committed membership epoch token, if any.
    pub fn committed_epoch(&self) -> Option<&CommittedEpochToken> {
        self.committed_epoch.as_ref()
    }

    /// Returns whether `actor_uri` is currently marked dormant awaiting snapshot wake.
    pub fn is_actor_dormant(&self, actor_uri: &str) -> bool {
        self.dormant_actors.contains(actor_uri)
    }

    /// Returns the committed actor placement record for `actor_uri`, if admitted.
    pub fn actor_placement(&self, actor_uri: &str) -> Option<&CommittedActorPlacement> {
        self.actor_placements.get(actor_uri)
    }

    /// Renews an actor's placement lease for the current healthy owner at the exact current epoch.
    pub fn renew_lease(
        &mut self,
        actor_id: &str,
        node_id: &str,
        presented_epoch: u64,
        now_tick: u64,
    ) -> Result<ActorPlacementLease, ClusterRouterError> {
        self.ensure_not_quarantined(actor_id)?;
        self.require_healthy_node(node_id)?;
        let current = self.require_lease(actor_id)?.clone();
        validate_epoch_and_owner(&current, node_id, presented_epoch)?;
        if current.is_expired_at(now_tick) {
            return Err(ClusterRouterError::LeaseExpired {
                actor_id: actor_id.to_string(),
                owner_node: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick,
            });
        }
        let renewed = build_lease(actor_id, node_id, current.placement_epoch, now_tick, self.lease_duration_ticks);
        self.leases.insert(actor_id.to_string(), renewed.clone());
        Ok(renewed)
    }

    pub(super) fn require_healthy_node(&self, node_id: &str) -> Result<(), ClusterRouterError> {
        let Some(&state) = self.nodes.get(node_id) else {
            return Err(ClusterRouterError::UnknownNode(node_id.to_string()));
        };
        if state != ClusterNodeState::Healthy {
            return Err(ClusterRouterError::NodeUnavailable {
                node_id: node_id.to_string(),
                state,
            });
        }
        Ok(())
    }

    pub(super) fn require_lease(&self, actor_id: &str) -> Result<&ActorPlacementLease, ClusterRouterError> {
        self.leases.get(actor_id).ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))
    }

    pub(super) fn ensure_not_quarantined(&self, actor_id: &str) -> Result<(), ClusterRouterError> {
        if let Some(capsule) = self.quarantines.get(actor_id) {
            return Err(ClusterRouterError::ActorQuarantined {
                actor_id: actor_id.to_string(),
                capsule_ref: capsule.capsule_ref.clone(),
            });
        }
        Ok(())
    }
}
