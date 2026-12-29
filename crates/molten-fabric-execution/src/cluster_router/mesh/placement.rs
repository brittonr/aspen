//! Raft-committed epoch admission, generic `actor://<namespace>/<key>` placement
//! resolution, dormant snapshot sleep/wake, and snapshot integrity helpers.
//!
//! r[impl molten.addressable_actor.location_transparent_cluster_mesh]
//! r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

use molten_core::addressable_actor::ActorMeshIssue;
use molten_core::addressable_actor::ActorUri;
use molten_core::addressable_actor::CommittedActorPlacement;
use molten_core::addressable_actor::validate_committed_actor_placement;
use molten_core::fabric_membership::CommittedEpochAdvance;
use molten_core::fabric_membership::CommittedEpochToken;
use molten_core::fabric_membership::OwnerIncarnationCheck;
use molten_core::fabric_membership::validate_committed_epoch_advance;
use molten_core::fabric_membership::validate_committed_epoch_token;
use molten_core::fabric_membership::verify_committed_owner_incarnation;

use super::super::digest::blake3_ref;
use super::super::digest::build_lease;
use super::super::error::ClusterRouterError;
use super::super::router::ClusterActorRouter;
use super::super::router::NodeLocalReplica;
use super::super::types::ActorPlacementLease;
use super::super::types::ActorSnapshot;
use super::super::types::ClusterNodeState;
use super::super::types::NodeArch;
use super::types::DormantWakeReceipt;
use super::types::UncertainEffectInput;
use super::types::UncertainEffectRecord;

impl ClusterActorRouter {
    /// Installs or monotonically advances the Raft-committed cluster membership epoch.
    // r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
    pub fn commit_membership_epoch(&mut self, token: CommittedEpochToken) -> Result<(), ClusterRouterError> {
        validate_committed_epoch_token(&token).map_err(|issue| ClusterRouterError::InvalidCommittedEpoch {
            reason: format!("{issue:?}"),
        })?;
        if let Some(previous) = &self.committed_epoch {
            validate_committed_epoch_advance(CommittedEpochAdvance { previous, next: &token }).map_err(|issue| {
                ClusterRouterError::InvalidCommittedEpoch {
                    reason: format!("{issue:?}"),
                }
            })?;
        }
        for node in &token.active_nodes {
            self.nodes.entry(node.clone()).or_insert(ClusterNodeState::Healthy);
            self.node_arches.entry(node.clone()).or_insert(NodeArch::X86_64Linux);
        }
        for node in &token.unavailable_nodes {
            self.nodes.insert(node.clone(), ClusterNodeState::Crashed);
            self.node_replicas.retain(|(n, _), _| n != node);
        }
        self.committed_epoch = Some(token);
        Ok(())
    }

    /// Admits a Raft-committed generic `actor://<namespace>/<key>` placement into the cluster
    /// mesh, denying uncommitted advisory observations fail-closed.
    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    pub fn admit_committed_actor_placement(
        &mut self,
        placement: CommittedActorPlacement,
        initial_state: Vec<u8>,
        now_tick: u64,
    ) -> Result<ActorPlacementLease, ClusterRouterError> {
        let canonical_uri = placement.actor_uri.canonical_uri();
        validate_committed_actor_placement(&placement).map_err(|issue| map_mesh_issue(&canonical_uri, issue))?;
        self.verify_owner_active_in_epoch(&placement)?;
        if self.leases.contains_key(&canonical_uri) {
            return Err(ClusterRouterError::ActorAlreadyPlaced(canonical_uri));
        }
        self.require_healthy_node(&placement.owner_node)?;

        let state_ref = blake3_ref(&initial_state);
        let lease = build_lease(
            &canonical_uri,
            &placement.owner_node,
            placement.fence.placement_epoch,
            now_tick,
            self.lease_duration_ticks,
        );
        self.leases.insert(canonical_uri.clone(), lease.clone());
        self.initial_states.insert(canonical_uri.clone(), initial_state.clone());
        self.committed_logs.insert(canonical_uri.clone(), Vec::new());
        self.snapshots.insert(canonical_uri.clone(), ActorSnapshot {
            actor_id: canonical_uri.clone(),
            last_seq: 0,
            state_bytes: initial_state.clone(),
            state_ref,
        });
        self.node_replicas.insert((placement.owner_node.clone(), canonical_uri.clone()), NodeLocalReplica {
            last_seq: 0,
            state_bytes: initial_state,
        });
        self.actor_placements.insert(canonical_uri, placement);
        Ok(lease)
    }

    /// Resolves `actor://<namespace>/<key>` strictly against Raft-committed placements.
    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    pub fn resolve_actor_owner(&self, actor_uri: &str) -> Result<&CommittedActorPlacement, ClusterRouterError> {
        let uri = parse_uri_or_err(actor_uri)?;
        let canonical = uri.canonical_uri();
        let placement = self
            .actor_placements
            .get(&canonical)
            .ok_or_else(|| ClusterRouterError::UnknownActor(canonical.clone()))?;
        validate_committed_actor_placement(placement).map_err(|issue| map_mesh_issue(&canonical, issue))?;
        Ok(placement)
    }

    /// Checkpoints and puts a running actor into dormant state, evicting in-memory owner state.
    pub fn sleep_actor_dormant(&mut self, actor_uri: &str) -> Result<ActorSnapshot, ClusterRouterError> {
        let placement = self.resolve_actor_owner(actor_uri)?.clone();
        let canonical = placement.actor_uri.canonical_uri();
        self.ensure_not_quarantined(&canonical)?;
        let snapshot = self.verify_durable_snapshot(&canonical)?;
        self.node_replicas.remove(&(placement.owner_node, canonical.clone()));
        self.dormant_actors.insert(canonical);
        Ok(snapshot)
    }

    /// Wakes a dormant actor from its verified durable snapshot on its authoritative owner,
    /// advancing `incarnation_id` monotonically to fence pre-sleep handles.
    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    pub fn wake_dormant_actor(&mut self, actor_uri: &str) -> Result<DormantWakeReceipt, ClusterRouterError> {
        let mut placement = self.resolve_actor_owner(actor_uri)?.clone();
        let canonical = placement.actor_uri.canonical_uri();
        self.ensure_not_quarantined(&canonical)?;
        self.require_healthy_node(&placement.owner_node)?;
        let snapshot = self.verify_durable_snapshot(&canonical)?;
        let next_fence = placement.fence.next_rewake().ok_or_else(|| ClusterRouterError::EpochOverflow {
            actor_id: canonical.clone(),
        })?;
        placement.fence = next_fence;
        self.actor_placements.insert(canonical.clone(), placement.clone());
        self.node_replicas.insert((placement.owner_node.clone(), canonical.clone()), NodeLocalReplica {
            last_seq: snapshot.last_seq,
            state_bytes: snapshot.state_bytes,
        });
        self.dormant_actors.remove(&canonical);
        Ok(DormantWakeReceipt {
            actor_uri: canonical,
            owner_node: placement.owner_node,
            placement_epoch: next_fence.placement_epoch,
            incarnation_id: next_fence.incarnation_id,
            restored_seq: snapshot.last_seq,
            verified_snapshot_ref: snapshot.state_ref,
        })
    }

    /// Records an interrupted external effect as `Uncertain` so retries never silently re-apply.
    pub fn record_uncertain_post_effect(&mut self, input: UncertainEffectInput<'_>) -> Result<(), ClusterRouterError> {
        let uri = parse_uri_or_err(input.actor_uri)?;
        let canonical = uri.canonical_uri();
        let _ = self.resolve_actor_owner(&canonical)?;
        self.uncertain_effects.insert(
            (canonical.clone(), input.logical_request_id.to_string()),
            UncertainEffectRecord {
                actor_uri: canonical,
                logical_request_id: input.logical_request_id.to_string(),
                effect_ref: input.effect_ref.to_string(),
            },
        );
        Ok(())
    }

    pub(super) fn require_committed_epoch(&self) -> Result<&CommittedEpochToken, ClusterRouterError> {
        self.committed_epoch.as_ref().ok_or(ClusterRouterError::CommittedMembershipEpochRequired)
    }

    pub(super) fn verify_owner_active_in_epoch(
        &self,
        placement: &CommittedActorPlacement,
    ) -> Result<(), ClusterRouterError> {
        let epoch = self.require_committed_epoch()?;
        verify_committed_owner_incarnation(OwnerIncarnationCheck {
            token: epoch,
            owner_node: &placement.owner_node,
            expected_placement_epoch: placement.fence.placement_epoch,
            expected_incarnation_id: placement.fence.incarnation_id,
            presented_placement_epoch: placement.fence.placement_epoch,
            presented_incarnation_id: placement.fence.incarnation_id,
        })
        .map_err(|issue| ClusterRouterError::InvalidCommittedEpoch {
            reason: format!("{issue:?}"),
        })
    }

    pub(super) fn verify_durable_snapshot(&self, canonical_uri: &str) -> Result<ActorSnapshot, ClusterRouterError> {
        let snapshot = self
            .snapshots
            .get(canonical_uri)
            .ok_or_else(|| ClusterRouterError::UnknownActor(canonical_uri.to_string()))?
            .clone();
        let actual_ref = blake3_ref(&snapshot.state_bytes);
        if actual_ref != snapshot.state_ref {
            return Err(ClusterRouterError::SnapshotIntegrityMismatch {
                actor_uri: canonical_uri.to_string(),
                expected_ref: snapshot.state_ref,
                actual_ref,
            });
        }
        Ok(snapshot)
    }
}

pub(super) fn parse_uri_or_err(raw: &str) -> Result<ActorUri, ClusterRouterError> {
    ActorUri::parse(raw).map_err(|issue| ClusterRouterError::InvalidActorUri {
        uri: raw.to_string(),
        reason: issue.code().to_string(),
    })
}

pub(super) fn map_mesh_issue(actor_uri: &str, issue: ActorMeshIssue) -> ClusterRouterError {
    match issue {
        ActorMeshIssue::UncommittedAdvisoryPlacement => ClusterRouterError::UncommittedAdvisoryPlacement {
            actor_uri: actor_uri.to_string(),
            reason: issue.code().to_string(),
        },
        other => ClusterRouterError::InvalidActorUri {
            uri: actor_uri.to_string(),
            reason: other.code().to_string(),
        },
    }
}
