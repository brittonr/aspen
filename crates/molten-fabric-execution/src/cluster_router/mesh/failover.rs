//! Raft-epoch-fenced failover for generic addressable actors in
//! [`super::super::ClusterActorRouter`].
//!
//! r[impl molten.addressable_actor.location_transparent_cluster_mesh]
//! r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

use molten_core::addressable_actor::ACTOR_CLUSTER_PLACEMENT_SCHEMA;
use molten_core::addressable_actor::ActorIncarnationFence;
use molten_core::addressable_actor::ActorPlacementAuthority;
use molten_core::addressable_actor::CommittedActorPlacement;
use molten_core::addressable_actor::FailoverFenceTransition;
use molten_core::addressable_actor::validate_failover_fence_transition;
use molten_core::fabric_membership::select_deterministic_actor_owner;

use super::super::error::ClusterRouterError;
use super::super::failover::TransferOwnershipPlan;
use super::super::router::ClusterActorRouter;
use super::super::types::ClusterActorHandler;
use super::super::types::ClusterNodeState;
use super::placement::map_mesh_issue;
use super::types::RaftFailoverReceipt;
use super::types::RaftFailoverRequest;

impl ClusterActorRouter {
    /// Fails over a generic actor under a Raft-committed membership/placement epoch, waking from
    /// verified durable state on a healthy target node and fencing out the prior incarnation.
    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    // r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
    pub fn failover_actor_with_raft_epoch<H: ClusterActorHandler>(
        &mut self,
        req: RaftFailoverRequest<'_>,
        replay_handler: &mut H,
    ) -> Result<RaftFailoverReceipt, ClusterRouterError> {
        let previous = self.resolve_actor_owner(req.actor_uri)?.clone();
        let canonical = previous.actor_uri.canonical_uri();
        self.ensure_not_quarantined(&canonical)?;
        if self.committed_epoch.as_ref() != Some(&req.next_epoch) {
            self.commit_membership_epoch(req.next_epoch.clone())?;
        }
        let target_node = match req.target_node {
            Some(node) => node.to_string(),
            None => select_deterministic_actor_owner(&req.next_epoch, &previous.actor_uri.uri_ref(), &[previous
                .owner_node
                .as_str()])
            .map_err(|issue| ClusterRouterError::InvalidCommittedEpoch {
                reason: format!("{issue:?}"),
            })?,
        };
        self.require_healthy_node(&target_node)?;

        let current_lease = self.require_lease(&canonical)?.clone();
        let is_owner_fenced_in_raft = req.next_epoch.unavailable_nodes.iter().any(|n| n == &previous.owner_node);
        let is_owner_draining = self.nodes.get(&previous.owner_node) == Some(&ClusterNodeState::Draining);
        if !is_owner_fenced_in_raft && !is_owner_draining && !current_lease.is_expired_at(req.now_tick) {
            return Err(ClusterRouterError::LeaseNotExpired {
                actor_id: canonical,
                current_owner: current_lease.owner_node,
                expires_at_tick: current_lease.expires_at_tick,
                now_tick: req.now_tick,
            });
        }
        let _ = self.verify_durable_snapshot(&canonical)?;

        let next_placement = build_next_raft_placement(&previous, &req, &target_node, &canonical)?;
        let next_fence = next_placement.fence;
        let receipt = self.transfer_ownership_at_epoch(
            TransferOwnershipPlan {
                actor_id: &canonical,
                current: &current_lease,
                target_node: &target_node,
                new_epoch: next_fence.placement_epoch,
                now_tick: req.now_tick,
            },
            replay_handler,
        )?;
        self.actor_placements.insert(canonical.clone(), next_placement);
        self.dormant_actors.remove(&canonical);
        let replayed_entries =
            u64::try_from(receipt.replayed_entries).map_err(|_| ClusterRouterError::SequenceOverflow {
                actor_id: canonical.clone(),
            })?;
        Ok(RaftFailoverReceipt {
            actor_uri: canonical,
            previous_owner: previous.owner_node,
            previous_fence: previous.fence,
            new_owner: target_node,
            new_fence: next_fence,
            membership_epoch: req.next_epoch.membership_epoch,
            woke_from_snapshot: true,
            replayed_entries,
            verified_state_ref: receipt.verified_state_ref,
            lease: receipt.lease,
        })
    }
}

fn build_next_raft_placement(
    previous: &CommittedActorPlacement,
    req: &RaftFailoverRequest<'_>,
    target_node: &str,
    canonical: &str,
) -> Result<CommittedActorPlacement, ClusterRouterError> {
    let min_next_fence = previous.fence.next_failover().ok_or_else(|| ClusterRouterError::EpochOverflow {
        actor_id: canonical.to_string(),
    })?;
    let next_fence = ActorIncarnationFence {
        placement_epoch: req.next_epoch.placement_epoch.max(min_next_fence.placement_epoch),
        incarnation_id: min_next_fence.incarnation_id,
    };
    let next_placement = CommittedActorPlacement {
        schema: ACTOR_CLUSTER_PLACEMENT_SCHEMA.to_string(),
        actor_uri: previous.actor_uri.clone(),
        owner_node: target_node.to_string(),
        fence: next_fence,
        authority: ActorPlacementAuthority::CommittedRaft {
            membership_epoch: req.next_epoch.membership_epoch,
            raft_term: req.next_epoch.raft_term,
            raft_log_index: req.next_epoch.raft_log_index,
            commit_receipt_ref: req.next_epoch.commit_receipt_ref.clone(),
        },
    };
    validate_failover_fence_transition(FailoverFenceTransition {
        previous,
        next: &next_placement,
    })
    .map_err(|issue| map_mesh_issue(canonical, issue))?;
    Ok(next_placement)
}
