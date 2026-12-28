//! Lease-fenced command execution and quarantine emission for [`ClusterActorRouter`].

use super::digest::QuarantineCapsuleInput;
use super::digest::blake3_ref;
use super::digest::build_quarantine_capsule;
use super::digest::domain_ref;
use super::digest::validate_epoch_and_owner;
use super::error::ClusterRouterError;
use super::router::ClusterActorRouter;
use super::router::NodeLocalReplica;
use super::types::ActorExecutionReceipt;
use super::types::ActorExecutionRequest;
use super::types::ActorLogEntry;
use super::types::ActorSnapshot;
use super::types::ClusterActorHandler;
use super::types::QuarantineReason;

impl ClusterActorRouter {
    /// Executes one command against `req.actor_id` on `req.node_id` under strict epoch + lease
    /// fencing.
    ///
    /// - Rejects stale epochs with [`ClusterRouterError::StalePlacementEpoch`].
    /// - Deduplicates already-committed `command_id`s with zero duplicate side effects.
    /// - Automatically emits a [`super::QuarantineReplayCapsule`] on actor trap, budget breach, or
    ///   divergence.
    pub fn execute_on_node<H: ClusterActorHandler>(
        &mut self,
        req: &ActorExecutionRequest<'_>,
        handler: &mut H,
    ) -> Result<ActorExecutionReceipt, ClusterRouterError> {
        let actor_id = req.actor_id;
        let node_id = req.node_id;
        let command_id = req.command_id;
        let payload = req.payload;
        self.ensure_not_quarantined(actor_id)?;
        let current = self.require_lease(actor_id)?.clone();
        validate_epoch_and_owner(&current, node_id, req.presented_epoch)?;
        self.require_healthy_node(node_id)?;
        if current.is_expired_at(req.now_tick) {
            return Err(ClusterRouterError::LeaseExpired {
                actor_id: actor_id.to_string(),
                owner_node: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick: req.now_tick,
            });
        }

        if let Some(existing) = self.applied_commands.get(&(actor_id.to_string(), command_id.to_string())) {
            let mut dedup = existing.clone();
            dedup.deduplicated = true;
            return Ok(dedup);
        }

        let snapshot = self
            .snapshots
            .get(actor_id)
            .ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        let next_seq = snapshot.last_seq.checked_add(1).ok_or_else(|| ClusterRouterError::SequenceOverflow {
            actor_id: actor_id.to_string(),
        })?;
        let input_ref = blake3_ref(payload);

        match handler.apply(&snapshot.state_bytes, command_id, payload) {
            Ok(step) => {
                let after_state_ref = blake3_ref(&step.new_state);
                let entry = ActorLogEntry {
                    actor_id: actor_id.to_string(),
                    seq: next_seq,
                    placement_epoch: current.placement_epoch,
                    owner_node: node_id.to_string(),
                    command_id: command_id.to_string(),
                    payload: payload.to_vec(),
                    after_state_bytes: step.new_state.clone(),
                    after_state_ref: after_state_ref.clone(),
                    effect_ref: step.effect_request_ref,
                    effect_response_ref: step.effect_response_ref,
                    output_ref: step.output_ref.clone(),
                };
                if let Some(log) = self.committed_logs.get_mut(actor_id) {
                    log.push(entry);
                }
                self.snapshots.insert(actor_id.to_string(), ActorSnapshot {
                    actor_id: actor_id.to_string(),
                    last_seq: next_seq,
                    state_bytes: step.new_state.clone(),
                    state_ref: after_state_ref.clone(),
                });
                self.node_replicas.insert((node_id.to_string(), actor_id.to_string()), NodeLocalReplica {
                    last_seq: next_seq,
                    state_bytes: step.new_state,
                });
                let receipt = ActorExecutionReceipt {
                    actor_id: actor_id.to_string(),
                    node_id: node_id.to_string(),
                    placement_epoch: current.placement_epoch,
                    seq: next_seq,
                    command_id: command_id.to_string(),
                    after_state_ref,
                    output_ref: step.output_ref,
                    deduplicated: false,
                };
                self.applied_commands.insert((actor_id.to_string(), command_id.to_string()), receipt.clone());
                Ok(receipt)
            }
            Err(reason) => {
                let (expected_ref, actual_ref) = match &reason {
                    QuarantineReason::ReplayDivergence {
                        expected_state_ref,
                        actual_state_ref,
                    } => (expected_state_ref.clone(), actual_state_ref.clone()),
                    _ => (
                        snapshot.state_ref.clone(),
                        domain_ref("aspen.quarantine-state.v1", &[
                            actor_id.as_bytes(),
                            command_id.as_bytes(),
                            reason.detail_string().as_bytes(),
                        ]),
                    ),
                };
                let log_len = self.committed_logs.get(actor_id).map_or(0, Vec::len);
                let capsule = build_quarantine_capsule(QuarantineCapsuleInput {
                    actor_id,
                    node_id,
                    placement_epoch: current.placement_epoch,
                    failed_seq: next_seq,
                    lease_fence_digest: &current.fence_digest,
                    command_id,
                    reason,
                    expected_state_ref: expected_ref,
                    actual_state_ref: actual_ref,
                    input_ref,
                    effect_request_ref: domain_ref("aspen.actor-effect-request.v1", &[
                        actor_id.as_bytes(),
                        command_id.as_bytes(),
                        payload,
                    ]),
                    effect_response_ref: domain_ref("aspen.actor-effect-response.v1", &[
                        node_id.as_bytes(),
                        &current.placement_epoch.to_le_bytes(),
                        &next_seq.to_le_bytes(),
                        command_id.as_bytes(),
                    ]),
                    output_ref: domain_ref("aspen.actor-output.v1", &[
                        actor_id.as_bytes(),
                        &next_seq.to_le_bytes(),
                        command_id.as_bytes(),
                    ]),
                    replayed_log_len: log_len,
                });
                self.quarantines.insert(actor_id.to_string(), capsule.clone());
                Err(ClusterRouterError::Quarantined(Box::new(capsule)))
            }
        }
    }
}
