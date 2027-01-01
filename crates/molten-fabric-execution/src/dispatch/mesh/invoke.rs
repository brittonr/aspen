//! Location-transparent remote forwarding, deduplicated invocation, and fenced owner
//! write enforcement for [`super::super::ClusterActorRouter`].
//!
//! r[impl molten.addressable_actor.location_transparent_cluster_mesh]

use super::super::types::ClusterActorHandler;
use super::types::ClusterForwardTransport;

struct DedupReplayContext<'a> {
    canonical_uri: &'a str,
    caller_node: &'a str,
    placement: &'a molten_core::addressable_actor::CommittedEntityPlacement,
    dedup_key: &'a molten_core::addressable_actor::EntityInvocationDedupKey,
    forwarded: bool,
    woke_from_snapshot: bool,
}

impl super::super::broker::ClusterActorRouter {
    /// Routes an invocation to `req.actor_uri` from any caller node via Raft-committed placement,
    /// forwarding over `transport` when remote, waking dormant snapshots, and deduplicating
    /// retries.
    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    pub fn invoke_actor_uri<H: ClusterActorHandler, T: ClusterForwardTransport>(
        &mut self,
        req: &super::types::ClusterInvocationRequest<'_>,
        handler: &mut H,
        transport: &mut T,
    ) -> Result<super::types::ClusterInvocationReceipt, super::super::fault::ClusterRouterError> {
        let uri = super::placement::parse_uri_or_err(req.actor_uri)?;
        let canonical = uri.canonical_uri();
        self.require_healthy_node(req.caller_node)?;
        let dedup_key =
            molten_core::addressable_actor::EntityInvocationDedupKey::derive(&uri, req.logical_request_id, req.payload)
                .map_err(|issue| super::placement::map_routing_issue(&canonical, issue))?;

        let mut placement = self.resolve_actor_owner(&canonical)?.clone();
        self.verify_owner_active_in_epoch(&placement)?;
        self.require_healthy_node(&placement.owner_node)?;

        let mut was_woken_from_snapshot = false;
        if self.dormant_actors.contains(&canonical) {
            let wake = self.wake_dormant_actor(&canonical)?;
            placement.fence.incarnation_id = wake.incarnation_id;
            was_woken_from_snapshot = true;
        }

        let is_forwarded = req.caller_node != placement.owner_node;
        if is_forwarded {
            transport.forward(&super::types::ForwardedActorFrame {
                actor_uri: canonical.clone(),
                caller_node: req.caller_node.to_string(),
                target_owner_node: placement.owner_node.clone(),
                placement_epoch: placement.fence.placement_epoch,
                incarnation_id: placement.fence.incarnation_id,
                dedup_key: dedup_key.clone(),
                payload: req.payload.to_vec(),
                now_tick: req.now_tick,
            })?;
        }

        if let Some(replay) = self.check_uncertain_or_dedup(DedupReplayContext {
            canonical_uri: &canonical,
            caller_node: req.caller_node,
            placement: &placement,
            dedup_key: &dedup_key,
            forwarded: is_forwarded,
            woke_from_snapshot: was_woken_from_snapshot,
        })? {
            return Ok(replay);
        }

        let exec = self.execute_on_node(
            &super::super::types::ActorInvocationRequest {
                actor_id: &canonical,
                node_id: &placement.owner_node,
                presented_epoch: placement.fence.placement_epoch,
                command_id: req.logical_request_id,
                payload: req.payload,
                now_tick: req.now_tick,
            },
            handler,
        )?;
        let receipt = super::types::ClusterInvocationReceipt {
            actor_uri: canonical.clone(),
            caller_node: req.caller_node.to_string(),
            owner_node: placement.owner_node,
            forwarded: is_forwarded,
            woke_from_snapshot: was_woken_from_snapshot,
            placement_epoch: placement.fence.placement_epoch,
            incarnation_id: placement.fence.incarnation_id,
            seq: exec.seq,
            logical_request_id: req.logical_request_id.to_string(),
            dedup_key,
            after_state_ref: exec.after_state_ref,
            output_ref: exec.output_ref,
            outcome: molten_core::addressable_actor::EntityInvocationOutcomeClass::Committed,
            deduplicated: false,
        };
        self.invocation_dedup_records
            .insert((canonical, req.logical_request_id.to_string()), receipt.clone());
        Ok(receipt)
    }

    /// Executes a direct owner write only if `(node_id, placement_epoch, incarnation_id)` matches
    /// the authoritative Raft-committed incarnation fence fail-closed.
    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    pub fn execute_fenced_write<H: ClusterActorHandler>(
        &mut self,
        attempt: &super::types::FencedWriteAttempt<'_>,
        handler: &mut H,
    ) -> Result<super::types::ClusterInvocationReceipt, super::super::fault::ClusterRouterError> {
        let placement = self.resolve_actor_owner(attempt.actor_uri)?.clone();
        let canonical = placement.actor_uri.canonical_uri();
        molten_core::addressable_actor::validate_incarnation_fence(
            &placement,
            attempt.node_id,
            attempt.presented_fence,
        )
        .map_err(|issue| match issue {
            molten_core::addressable_actor::EntityFabricnetIssue::StalePlacementEpoch { .. }
            | molten_core::addressable_actor::EntityFabricnetIssue::StaleIncarnation { .. } => {
                super::super::fault::ClusterRouterError::StaleIncarnationFence {
                    actor_uri: canonical.clone(),
                    node_id: attempt.node_id.to_string(),
                    expected_epoch: placement.fence.placement_epoch,
                    expected_incarnation: placement.fence.incarnation_id,
                    actual_epoch: attempt.presented_fence.placement_epoch,
                    actual_incarnation: attempt.presented_fence.incarnation_id,
                }
            }
            molten_core::addressable_actor::EntityFabricnetIssue::OwnerNodeMismatch { expected, actual } => {
                super::super::fault::ClusterRouterError::NotLeaseOwner {
                    actor_id: canonical.clone(),
                    presented_node: actual,
                    actual_owner: expected,
                }
            }
            other => super::placement::map_routing_issue(&canonical, other),
        })?;
        self.verify_owner_active_in_epoch(&placement)?;
        let mut local_transport = super::types::RecordingForwardTransport::new();
        self.invoke_actor_uri(
            &super::types::ClusterInvocationRequest {
                caller_node: attempt.node_id,
                actor_uri: &canonical,
                logical_request_id: attempt.logical_request_id,
                payload: attempt.payload,
                now_tick: attempt.now_tick,
            },
            handler,
            &mut local_transport,
        )
    }

    fn check_uncertain_or_dedup(
        &self,
        ctx: DedupReplayContext<'_>,
    ) -> Result<Option<super::types::ClusterInvocationReceipt>, super::super::fault::ClusterRouterError> {
        let lookup = (ctx.canonical_uri.to_string(), ctx.dedup_key.logical_request_id.clone());
        if let Some(uncertain) = self.uncertain_effects.get(&lookup) {
            return Err(super::super::fault::ClusterRouterError::UncertainPostEffectPending {
                actor_uri: ctx.canonical_uri.to_string(),
                logical_request_id: ctx.dedup_key.logical_request_id.clone(),
                effect_ref: uncertain.effect_ref.clone(),
            });
        }
        let Some(existing) = self.invocation_dedup_records.get(&lookup) else {
            return Ok(None);
        };
        match molten_core::addressable_actor::classify_invocation_dedup(
            molten_core::addressable_actor::DedupComparison {
                committed: &existing.dedup_key,
                incoming: ctx.dedup_key,
            },
        ) {
            molten_core::addressable_actor::EntityDedupVerdict::ExactReplay => {
                let mut replay = existing.clone();
                replay.caller_node = ctx.caller_node.to_string();
                replay.owner_node = ctx.placement.owner_node.clone();
                replay.forwarded = ctx.forwarded;
                replay.woke_from_snapshot = ctx.woke_from_snapshot;
                replay.placement_epoch = ctx.placement.fence.placement_epoch;
                replay.incarnation_id = ctx.placement.fence.incarnation_id;
                replay.outcome = molten_core::addressable_actor::EntityInvocationOutcomeClass::DeduplicatedReplay;
                replay.deduplicated = true;
                Ok(Some(replay))
            }
            molten_core::addressable_actor::EntityDedupVerdict::PayloadConflict
            | molten_core::addressable_actor::EntityDedupVerdict::Distinct => {
                Err(super::super::fault::ClusterRouterError::DedupPayloadConflict {
                    actor_uri: ctx.canonical_uri.to_string(),
                    logical_request_id: ctx.dedup_key.logical_request_id.clone(),
                    committed_payload_ref: existing.dedup_key.payload_ref.clone(),
                    incoming_payload_ref: ctx.dedup_key.payload_ref.clone(),
                })
            }
        }
    }
}
