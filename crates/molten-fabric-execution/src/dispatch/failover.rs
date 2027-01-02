//! Lease-fenced failover, graceful drain/failback, and deterministic log replay for
//! [`ClusterActorRouter`].

use super::types::ClusterActorHandler;

/// Inputs for failing over an actor onto a healthy target node after lease expiry or drain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorHandoverRequest<'a> {
    pub actor_id: &'a str,
    pub target_node: &'a str,
    pub now_tick: u64,
}

/// Inputs for a graceful drain and failback between two healthy nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrainFailbackRequest<'a> {
    pub actor_id: &'a str,
    pub source_node: &'a str,
    pub target_node: &'a str,
    pub now_tick: u64,
}

pub(super) struct TransferOwnershipPlan<'a> {
    pub(super) actor_id: &'a str,
    pub(super) current: &'a super::types::ActorPlacementLease,
    pub(super) target_node: &'a str,
    pub(super) new_epoch: u64,
    pub(super) now_tick: u64,
}

impl super::broker::ClusterActorRouter {
    /// Fails over `actor_id` to `target_node` once the previous lease has expired (or the
    /// previous owner is `Draining`), replaying the committed log/snapshot onto `target_node`
    /// and advancing `placement_epoch` monotonically.
    pub fn failover_actor<H: ClusterActorHandler>(
        &mut self,
        request: ActorHandoverRequest<'_>,
        replay_handler: &mut H,
    ) -> Result<super::types::FailoverReceipt, super::fault::ClusterRouterError> {
        self.ensure_not_quarantined(request.actor_id)?;
        self.require_healthy_node(request.target_node)?;
        let current = self.require_lease(request.actor_id)?.clone();
        let is_owner_draining = self.nodes.get(&current.owner_node) == Some(&super::types::ClusterNodeState::Draining);
        if !is_owner_draining && !current.is_expired_at(request.now_tick) {
            return Err(super::fault::ClusterRouterError::LeaseNotExpired {
                actor_id: request.actor_id.to_string(),
                current_owner: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick: request.now_tick,
            });
        }
        let new_epoch =
            current
                .placement_epoch
                .checked_add(1)
                .ok_or_else(|| super::fault::ClusterRouterError::EpochOverflow {
                    actor_id: request.actor_id.to_string(),
                })?;
        debug_assert!(new_epoch > current.placement_epoch);
        debug_assert!(is_owner_draining || current.is_expired_at(request.now_tick));
        self.transfer_ownership_at_epoch(
            TransferOwnershipPlan {
                actor_id: request.actor_id,
                current: &current,
                target_node: request.target_node,
                new_epoch,
                now_tick: request.now_tick,
            },
            replay_handler,
        )
    }

    /// Performs a graceful drain and failback (`C -> B`) after `target_node` recovers and
    /// rejoins healthy, guaranteeing zero duplicate side effects and monotonic epoch fencing.
    pub fn drain_and_failback<H: ClusterActorHandler>(
        &mut self,
        request: DrainFailbackRequest<'_>,
        replay_handler: &mut H,
    ) -> Result<super::types::FailoverReceipt, super::fault::ClusterRouterError> {
        self.ensure_not_quarantined(request.actor_id)?;
        if request.source_node == request.target_node {
            return Err(super::fault::ClusterRouterError::SameSourceAndTargetNode(request.source_node.to_string()));
        }
        self.require_healthy_node(request.source_node)?;
        self.require_healthy_node(request.target_node)?;
        let current = self.require_lease(request.actor_id)?.clone();
        if current.owner_node != request.source_node {
            return Err(super::fault::ClusterRouterError::NotLeaseOwner {
                actor_id: request.actor_id.to_string(),
                presented_node: request.source_node.to_string(),
                actual_owner: current.owner_node,
            });
        }
        let new_epoch =
            current
                .placement_epoch
                .checked_add(1)
                .ok_or_else(|| super::fault::ClusterRouterError::EpochOverflow {
                    actor_id: request.actor_id.to_string(),
                })?;
        debug_assert_ne!(request.source_node, request.target_node);
        debug_assert!(new_epoch > current.placement_epoch);
        self.set_node_state(request.source_node, super::types::ClusterNodeState::Draining)?;
        let result = self.transfer_ownership_at_epoch(
            TransferOwnershipPlan {
                actor_id: request.actor_id,
                current: &current,
                target_node: request.target_node,
                new_epoch,
                now_tick: request.now_tick,
            },
            replay_handler,
        );
        self.set_node_state(request.source_node, super::types::ClusterNodeState::Healthy)?;
        result
    }

    pub(super) fn transfer_ownership_at_epoch<H: ClusterActorHandler>(
        &mut self,
        plan: TransferOwnershipPlan<'_>,
        replay_handler: &mut H,
    ) -> Result<super::types::FailoverReceipt, super::fault::ClusterRouterError> {
        let actor_id = plan.actor_id;
        let log = self
            .committed_logs
            .get(actor_id)
            .ok_or_else(|| super::fault::ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        let snapshot = self
            .snapshots
            .get(actor_id)
            .ok_or_else(|| super::fault::ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        let initial_state = self
            .initial_states
            .get(actor_id)
            .ok_or_else(|| super::fault::ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        let existing_replica = self.node_replicas.get(&(plan.target_node.to_string(), actor_id.to_string())).cloned();
        let (start_seq, mut state_bytes) = match existing_replica {
            Some(rep) if rep.last_seq <= snapshot.last_seq => (rep.last_seq, rep.state_bytes),
            Some(_) | None if log.is_empty() => (snapshot.last_seq, snapshot.state_bytes.clone()),
            Some(_) | None => (0, initial_state),
        };
        let replayed = self.replay_committed_log(&plan, &log, start_seq, &mut state_bytes, replay_handler)?;
        let verified_state_ref = self.verify_replayed_snapshot(&plan, &log, &snapshot, &state_bytes, replayed)?;
        self.node_replicas.insert(
            (plan.target_node.to_string(), actor_id.to_string()),
            super::broker::NodeLocalReplica {
                last_seq: snapshot.last_seq,
                state_bytes,
            },
        );
        let lease = super::digest::build_lease(super::digest::LeaseSpec {
            actor_id,
            owner_node: plan.target_node,
            placement_epoch: plan.new_epoch,
            granted_tick: plan.now_tick,
            lease_span_ticks: self.lease_span_ticks,
        });
        self.leases.insert(actor_id.to_string(), lease.clone());
        debug_assert_eq!(lease.placement_epoch, plan.new_epoch);
        debug_assert_eq!(verified_state_ref, snapshot.state_ref);
        Ok(super::types::FailoverReceipt {
            actor_id: actor_id.to_string(),
            previous_owner: plan.current.owner_node.clone(),
            previous_epoch: plan.current.placement_epoch,
            new_owner: plan.target_node.to_string(),
            new_epoch: plan.new_epoch,
            replayed_entries: replayed,
            verified_state_ref,
            lease,
        })
    }

    fn replay_committed_log<H: ClusterActorHandler>(
        &mut self,
        plan: &TransferOwnershipPlan<'_>,
        log: &[super::types::ActorLogEntry],
        start_seq: u64,
        state_bytes: &mut Vec<u8>,
        replay_handler: &mut H,
    ) -> Result<usize, super::fault::ClusterRouterError> {
        let mut replayed = 0usize;
        for entry in log.iter().filter(|e| e.seq > start_seq) {
            match replay_handler.apply(state_bytes, &entry.command_id, &entry.payload) {
                Ok(step) => {
                    let observed_ref = super::digest::blake3_ref(&step.new_state);
                    if observed_ref != entry.after_state_ref {
                        let reason = super::types::QuarantineReason::ReplayDivergence {
                            expected_state_ref: entry.after_state_ref.clone(),
                            actual_state_ref: observed_ref.clone(),
                        };
                        return Err(self.record_quarantine_capsule(super::digest::QuarantineCapsuleInput {
                            actor_id: plan.actor_id,
                            node_id: plan.target_node,
                            placement_epoch: plan.new_epoch,
                            failed_seq: entry.seq,
                            lease_fence_digest: &plan.current.fence_digest,
                            command_id: &entry.command_id,
                            reason,
                            expected_state_ref: entry.after_state_ref.clone(),
                            actual_state_ref: observed_ref,
                            input_ref: super::digest::blake3_ref(&entry.payload),
                            effect_request_ref: step.effect_request_ref,
                            effect_response_ref: step.effect_response_ref,
                            output_ref: step.output_ref,
                            replayed_log_len: replayed,
                        }));
                    }
                    *state_bytes = step.new_state;
                    replayed = replayed.saturating_add(1);
                }
                Err(reason) => {
                    let actual_ref = super::digest::domain_ref("aspen.quarantine-replay-error.v1", &[
                        plan.actor_id.as_bytes(),
                        entry.command_id.as_bytes(),
                        reason.detail_string().as_bytes(),
                    ]);
                    return Err(self.record_quarantine_capsule(super::digest::QuarantineCapsuleInput {
                        actor_id: plan.actor_id,
                        node_id: plan.target_node,
                        placement_epoch: plan.new_epoch,
                        failed_seq: entry.seq,
                        lease_fence_digest: &plan.current.fence_digest,
                        command_id: &entry.command_id,
                        reason,
                        expected_state_ref: entry.after_state_ref.clone(),
                        actual_state_ref: actual_ref,
                        input_ref: super::digest::blake3_ref(&entry.payload),
                        effect_request_ref: entry.effect_ref.clone(),
                        effect_response_ref: entry.effect_response_ref.clone(),
                        output_ref: entry.output_ref.clone(),
                        replayed_log_len: replayed,
                    }));
                }
            }
        }
        debug_assert!(replayed <= log.len());
        debug_assert!(!plan.actor_id.is_empty());
        Ok(replayed)
    }

    fn verify_replayed_snapshot(
        &mut self,
        plan: &TransferOwnershipPlan<'_>,
        log: &[super::types::ActorLogEntry],
        snapshot: &super::types::ActorSnapshot,
        state_bytes: &[u8],
        replayed: usize,
    ) -> Result<String, super::fault::ClusterRouterError> {
        let verified_state_ref = super::digest::blake3_ref(state_bytes);
        if verified_state_ref == snapshot.state_ref {
            return Ok(verified_state_ref);
        }
        let reason = super::types::QuarantineReason::ReplayDivergence {
            expected_state_ref: snapshot.state_ref.clone(),
            actual_state_ref: verified_state_ref.clone(),
        };
        let last_entry = log.last();
        let seq_bytes = snapshot.last_seq.to_le_bytes();
        let actor_bytes = plan.actor_id.as_bytes();
        let fallback = |domain, extra: &[u8]| super::digest::domain_ref(domain, &[actor_bytes, extra]);
        debug_assert_ne!(verified_state_ref, snapshot.state_ref);
        debug_assert!(replayed <= log.len());
        Err(self.record_quarantine_capsule(super::digest::QuarantineCapsuleInput {
            actor_id: plan.actor_id,
            node_id: plan.target_node,
            placement_epoch: plan.new_epoch,
            failed_seq: snapshot.last_seq,
            lease_fence_digest: &plan.current.fence_digest,
            command_id: last_entry.map_or("snapshot-verification", |e| e.command_id.as_str()),
            reason,
            expected_state_ref: snapshot.state_ref.clone(),
            actual_state_ref: verified_state_ref,
            input_ref: super::digest::blake3_ref(last_entry.map_or(&snapshot.state_bytes, |e| &e.payload)),
            effect_request_ref: last_entry
                .map_or_else(|| fallback("aspen.snapshot-effect-request.v1", &seq_bytes), |e| e.effect_ref.clone()),
            effect_response_ref: last_entry.map_or_else(
                || fallback("aspen.snapshot-effect-response.v1", &seq_bytes),
                |e| e.effect_response_ref.clone(),
            ),
            output_ref: last_entry
                .map_or_else(|| fallback("aspen.snapshot-output.v1", &snapshot.state_bytes), |e| e.output_ref.clone()),
            replayed_log_len: replayed,
        }))
    }

    fn record_quarantine_capsule(
        &mut self,
        input: super::digest::QuarantineCapsuleInput<'_>,
    ) -> super::fault::ClusterRouterError {
        let actor_id = input.actor_id.to_string();
        let capsule = super::digest::build_quarantine_capsule(input);
        self.quarantines.insert(actor_id, capsule.clone());
        super::fault::ClusterRouterError::Quarantined(Box::new(capsule))
    }
}
