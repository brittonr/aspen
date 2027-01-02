//! Lease-fenced command execution and quarantine emission for [`ClusterActorRouter`].

use super::types::ClusterActorHandler;

struct StepPosition {
    placement_epoch: u64,
    next_seq: u64,
}

impl super::broker::ClusterActorRouter {
    /// Executes one command against `req.actor_id` on `req.node_id` under strict epoch + lease
    /// fencing.
    ///
    /// - Rejects stale epochs with [`ClusterRouterError::StalePlacementEpoch`].
    /// - Deduplicates already-committed `command_id`s with zero duplicate side effects.
    /// - Automatically emits a [`super::QuarantineReplayCapsule`] on actor trap, budget breach, or
    ///   divergence.
    pub fn execute_on_node<H: ClusterActorHandler>(
        &mut self,
        req: &super::types::ActorInvocationRequest<'_>,
        handler: &mut H,
    ) -> Result<super::types::ActorInvocationReceipt, super::fault::ClusterRouterError> {
        let actor_id = req.actor_id;
        let node_id = req.node_id;
        let command_id = req.command_id;
        let payload = req.payload;
        self.ensure_not_quarantined(actor_id)?;
        let current = self.require_lease(actor_id)?.clone();
        super::digest::validate_epoch_and_owner(&current, node_id, req.presented_epoch)?;
        self.require_healthy_node(node_id)?;
        if current.is_expired_at(req.now_tick) {
            return Err(super::fault::ClusterRouterError::LeaseExpired {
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
            .ok_or_else(|| super::fault::ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        let next_seq =
            snapshot.last_seq.checked_add(1).ok_or_else(|| super::fault::ClusterRouterError::SequenceOverflow {
                actor_id: actor_id.to_string(),
            })?;
        debug_assert!(!current.is_expired_at(req.now_tick));
        debug_assert_eq!(next_seq, snapshot.last_seq.saturating_add(1));
        match handler.apply(&snapshot.state_bytes, command_id, payload) {
            Ok(step) => Ok(self.record_applied_step(
                req,
                StepPosition {
                    placement_epoch: current.placement_epoch,
                    next_seq,
                },
                step,
            )),
            Err(reason) => Err(self.record_execution_quarantine(req, &current, next_seq, &snapshot.state_ref, reason)),
        }
    }

    fn record_applied_step(
        &mut self,
        req: &super::types::ActorInvocationRequest<'_>,
        position: StepPosition,
        step: super::types::ActorStepResult,
    ) -> super::types::ActorInvocationReceipt {
        let StepPosition {
            placement_epoch,
            next_seq,
        } = position;
        let after_state_ref = super::digest::blake3_ref(&step.new_state);
        let entry = super::types::ActorLogEntry {
            actor_id: req.actor_id.to_string(),
            seq: next_seq,
            placement_epoch,
            owner_node: req.node_id.to_string(),
            command_id: req.command_id.to_string(),
            payload: req.payload.to_vec(),
            after_state_bytes: step.new_state.clone(),
            after_state_ref: after_state_ref.clone(),
            effect_ref: step.effect_request_ref,
            effect_response_ref: step.effect_response_ref,
            output_ref: step.output_ref.clone(),
        };
        if let Some(log) = self.committed_logs.get_mut(req.actor_id) {
            log.push(entry);
        }
        self.snapshots.insert(req.actor_id.to_string(), super::types::ActorSnapshot {
            actor_id: req.actor_id.to_string(),
            last_seq: next_seq,
            state_bytes: step.new_state.clone(),
            state_ref: after_state_ref.clone(),
        });
        self.node_replicas.insert(
            (req.node_id.to_string(), req.actor_id.to_string()),
            super::broker::NodeLocalReplica {
                last_seq: next_seq,
                state_bytes: step.new_state,
            },
        );
        let receipt = super::types::ActorInvocationReceipt {
            actor_id: req.actor_id.to_string(),
            node_id: req.node_id.to_string(),
            placement_epoch,
            seq: next_seq,
            command_id: req.command_id.to_string(),
            after_state_ref,
            output_ref: step.output_ref,
            deduplicated: false,
        };
        self.applied_commands
            .insert((req.actor_id.to_string(), req.command_id.to_string()), receipt.clone());
        debug_assert_eq!(receipt.seq, next_seq);
        debug_assert!(!receipt.deduplicated);
        receipt
    }

    fn record_execution_quarantine(
        &mut self,
        req: &super::types::ActorInvocationRequest<'_>,
        current: &super::types::ActorPlacementLease,
        next_seq: u64,
        snapshot_state_ref: &str,
        reason: super::types::QuarantineReason,
    ) -> super::fault::ClusterRouterError {
        let input_ref = super::digest::blake3_ref(req.payload);
        let (expected_ref, actual_ref) = match &reason {
            super::types::QuarantineReason::ReplayDivergence {
                expected_state_ref,
                actual_state_ref,
            } => (expected_state_ref.clone(), actual_state_ref.clone()),
            _ => (
                snapshot_state_ref.to_string(),
                super::digest::domain_ref("aspen.quarantine-state.v1", &[
                    req.actor_id.as_bytes(),
                    req.command_id.as_bytes(),
                    reason.detail_string().as_bytes(),
                ]),
            ),
        };
        let log_len = self.committed_logs.get(req.actor_id).map_or(0, Vec::len);
        let capsule = super::digest::build_quarantine_capsule(super::digest::QuarantineCapsuleInput {
            actor_id: req.actor_id,
            node_id: req.node_id,
            placement_epoch: current.placement_epoch,
            failed_seq: next_seq,
            lease_fence_digest: &current.fence_digest,
            command_id: req.command_id,
            reason,
            expected_state_ref: expected_ref,
            actual_state_ref: actual_ref,
            input_ref,
            effect_request_ref: super::digest::domain_ref("aspen.actor-effect-request.v1", &[
                req.actor_id.as_bytes(),
                req.command_id.as_bytes(),
                req.payload,
            ]),
            effect_response_ref: super::digest::domain_ref("aspen.actor-effect-response.v1", &[
                req.node_id.as_bytes(),
                &current.placement_epoch.to_le_bytes(),
                &next_seq.to_le_bytes(),
                req.command_id.as_bytes(),
            ]),
            output_ref: super::digest::domain_ref("aspen.actor-output.v1", &[
                req.actor_id.as_bytes(),
                &next_seq.to_le_bytes(),
                req.command_id.as_bytes(),
            ]),
            replayed_log_len: log_len,
        });
        self.quarantines.insert(req.actor_id.to_string(), capsule.clone());
        debug_assert!(self.quarantines.contains_key(req.actor_id));
        debug_assert_eq!(capsule.failed_seq, next_seq);
        super::fault::ClusterRouterError::Quarantined(Box::new(capsule))
    }

    pub fn migrate_actor_portable(
        &mut self,
        transfer: super::migration::PortableSnapshotTransfer<'_>,
    ) -> Result<super::types::CrossIsaMigrationReceiptV1, super::fault::ClusterRouterError> {
        let estimated_micros = u64::from(transfer.snapshot.linear_memory_pages)
            .saturating_mul(180)
            .saturating_add((transfer.snapshot.globals_canonical.len() as u64).saturating_mul(15))
            .saturating_add(120);
        super::migration::migrate_actor_portable_with_latency(self, super::migration::PortableTransferRequest {
            actor_id: transfer.actor_id,
            source_node: transfer.source_node,
            target_node: transfer.target_node,
            snapshot: transfer.snapshot,
            now_tick: transfer.now_tick,
            freeze_latency_micros: estimated_micros,
        })
    }

    pub fn migrate_actor_portable_with_latency(
        &mut self,
        request: super::migration::PortableTransferRequest<'_>,
    ) -> Result<super::types::CrossIsaMigrationReceiptV1, super::fault::ClusterRouterError> {
        super::migration::migrate_actor_portable_with_latency(self, request)
    }

    // r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
    pub fn commit_membership_epoch(
        &mut self,
        token: molten_core::fabric_membership::CommittedEpochToken,
    ) -> Result<(), super::fault::ClusterRouterError> {
        super::mesh::placement::commit_membership_epoch(self, token)
    }

    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    pub fn admit_committed_actor_placement(
        &mut self,
        placement: molten_core::addressable_actor::CommittedEntityPlacement,
        initial_state: Vec<u8>,
        now_tick: u64,
    ) -> Result<super::types::ActorPlacementLease, super::fault::ClusterRouterError> {
        super::mesh::placement::admit_committed_actor(self, placement, initial_state, now_tick)
    }

    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    pub fn resolve_actor_owner(
        &self,
        actor_uri: &str,
    ) -> Result<&molten_core::addressable_actor::CommittedEntityPlacement, super::fault::ClusterRouterError> {
        super::mesh::placement::resolve_actor_owner(self, actor_uri)
    }

    pub fn sleep_actor_dormant(
        &mut self,
        actor_uri: &str,
    ) -> Result<super::types::ActorSnapshot, super::fault::ClusterRouterError> {
        super::mesh::placement::sleep_actor_dormant(self, actor_uri)
    }

    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    pub fn wake_dormant_actor(
        &mut self,
        actor_uri: &str,
    ) -> Result<super::mesh::DormantWakeReceipt, super::fault::ClusterRouterError> {
        super::mesh::placement::wake_dormant_actor(self, actor_uri)
    }

    pub fn record_uncertain_post_effect(
        &mut self,
        input: super::mesh::UncertainEffectInput<'_>,
    ) -> Result<(), super::fault::ClusterRouterError> {
        super::mesh::placement::record_uncertain_post_effect(self, input)
    }

    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    // r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
    pub fn failover_actor_with_raft_epoch<H: ClusterActorHandler>(
        &mut self,
        req: super::mesh::RaftFailoverRequest<'_>,
        replay_handler: &mut H,
    ) -> Result<super::mesh::RaftFailoverReceipt, super::fault::ClusterRouterError> {
        super::mesh::failover::run_actor_with_raft_epoch(self, req, replay_handler)
    }

    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    pub fn invoke_actor_uri<H: ClusterActorHandler, T: super::mesh::ClusterForwardTransport>(
        &mut self,
        req: &super::mesh::ClusterInvocationRequest<'_>,
        handler: &mut H,
        transport: &mut T,
    ) -> Result<super::mesh::ClusterInvocationReceipt, super::fault::ClusterRouterError> {
        super::mesh::invoke::call_actor_uri(self, req, handler, transport)
    }

    // r[impl molten.addressable_actor.location_transparent_cluster_mesh]
    pub fn execute_fenced_write<H: ClusterActorHandler>(
        &mut self,
        attempt: &super::mesh::FencedWriteAttempt<'_>,
        handler: &mut H,
    ) -> Result<super::mesh::ClusterInvocationReceipt, super::fault::ClusterRouterError> {
        super::mesh::invoke::execute_fenced_write(self, attempt, handler)
    }
}
