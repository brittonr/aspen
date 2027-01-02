//! Single-ISA deterministic multi-node chaos simulation engine.

pub(super) struct ChaosSim {
    pub(super) config: super::super::types::ChaosRunConfig,
    pub(super) rng: super::super::types::SplitMix64,
    pub(super) tick: u64,
    pub(super) nodes: Vec<super::super::journal::SimNode>,
    pub(super) network: super::super::fabric::SimNetwork,
    pub(super) lease: super::super::journal::SimLease,
    pub(super) next_seq: u64,
    pub(super) acked_writes: Vec<super::super::journal::AckedWrite>,
    pub(super) ownership_log: Vec<super::super::journal::ActiveOwnershipObservation>,
    pub(super) trace: Vec<super::super::types::ChaosTraceEvent>,
    pub(super) stats: super::super::types::ChaosFaultStats,
    pub(super) unauthorized_effect_admitted: Option<String>,
}

pub(super) struct ChaosMilestones {
    pub(super) has_disk_loss_recovered: bool,
    pub(super) has_b_to_c_to_b_completed: bool,
}

pub(super) struct TraceCursor {
    pub(super) epoch: u64,
    pub(super) seq: u64,
}

impl ChaosSim {
    pub(super) fn new(config: super::super::types::ChaosRunConfig) -> Self {
        let nodes: Vec<_> =
            config.cluster_size.node_names().into_iter().map(super::super::journal::SimNode::new).collect();
        let lease = super::super::journal::SimLease {
            owner: 1, // node-b
            epoch: 1,
            expires_at: config.lease_ticks,
        };
        debug_assert!(nodes.len() >= 3);
        debug_assert!(lease.owner < nodes.len());
        Self {
            config,
            rng: super::super::types::SplitMix64::new(config.seed),
            tick: 0,
            nodes,
            network: super::super::fabric::SimNetwork::default(),
            lease,
            next_seq: 0,
            acked_writes: Vec::new(),
            ownership_log: Vec::new(),
            trace: Vec::new(),
            stats: super::super::types::ChaosFaultStats::default(),
            unauthorized_effect_admitted: None,
        }
    }

    pub(super) fn actor_id() -> &'static str {
        "actor-primary"
    }

    pub(super) fn record_trace(&mut self, kind: &'static str, node_idx: usize, cursor: TraceCursor, state_value: i64) {
        self.trace.push(super::super::oracle::build_trace_event(super::super::oracle::TraceEventInput {
            tick: self.tick,
            kind,
            node: &self.nodes[node_idx].name,
            actor_id: Self::actor_id(),
            epoch: cursor.epoch,
            seq: cursor.seq,
            state_value,
        }));
    }

    pub(super) fn record_ownership(&mut self, node_idx: usize, epoch: u64) {
        self.ownership_log.push(super::super::journal::ActiveOwnershipObservation {
            tick: self.tick,
            actor_id: Self::actor_id().to_string(),
            owner: self.nodes[node_idx].name.clone(),
            epoch,
        });
    }

    pub(super) fn catch_up_node_from_quorum(&mut self, target_idx: usize) {
        super::super::journal::catch_up_node(&mut self.nodes, target_idx);
    }

    pub(super) fn commit_on_owner(
        &mut self,
        owner_idx: usize,
        presented_epoch: u64,
        command_id: String,
        delta: i64,
    ) -> bool {
        if presented_epoch != self.lease.epoch || owner_idx != self.lease.owner || !self.nodes[owner_idx].alive {
            self.stats.stale_epoch_rejections = self.stats.stale_epoch_rejections.saturating_add(1);
            let cursor = TraceCursor {
                epoch: presented_epoch,
                seq: self.next_seq,
            };
            self.record_trace("stale-epoch-rejected", owner_idx, cursor, 0);
            return false;
        }
        if self.tick >= self.lease.expires_at {
            self.lease.expires_at = self.tick.saturating_add(self.config.lease_ticks);
        }
        if self.nodes[owner_idx].durable.applied_commands.contains(&command_id) {
            self.stats.duplicate_commands_suppressed = self.stats.duplicate_commands_suppressed.saturating_add(1);
            let cur = self.nodes[owner_idx].durable.current_value(Self::actor_id());
            let cursor = TraceCursor {
                epoch: presented_epoch,
                seq: self.next_seq,
            };
            self.record_trace("duplicate-suppressed", owner_idx, cursor, cur);
            return true;
        }

        self.record_ownership(owner_idx, presented_epoch);
        let prior = self.nodes[owner_idx].durable.current_value(Self::actor_id());
        let after = prior.wrapping_add(delta);
        self.next_seq = self.next_seq.saturating_add(1);
        let seq = self.next_seq;
        let entry = super::super::journal::ReplicatedEntry {
            seq,
            epoch: presented_epoch,
            command_id: command_id.clone(),
            actor_id: Self::actor_id().to_string(),
            delta,
            after_value: after,
        };
        let _ = self.nodes[owner_idx].durable.apply_entry(entry);
        self.nodes[owner_idx].volatile_dirty_buffer.push(command_id.clone());

        let mut ctx = super::super::fabric::ReplicationContext {
            nodes: &mut self.nodes,
            network: &mut self.network,
            tick: &mut self.tick,
            rng: &mut self.rng,
            stats: &mut self.stats,
        };
        super::super::fabric::replicate_to_quorum(&mut ctx, owner_idx, seq, self.config.cluster_size.quorum());
        self.acked_writes.push(super::super::journal::AckedWrite {
            seq,
            command_id,
            delta,
            expected_after_value: after,
        });
        let cursor = TraceCursor {
            epoch: presented_epoch,
            seq,
        };
        self.record_trace("write-committed", owner_idx, cursor, after);
        debug_assert_eq!(self.nodes[owner_idx].durable.current_value(Self::actor_id()), after);
        debug_assert_eq!(self.acked_writes.last().map(|w| w.seq), Some(seq));
        true
    }

    pub(super) fn verify_invariants(
        &self,
        milestones: ChaosMilestones,
    ) -> Result<(), super::super::fault::InvariantViolation> {
        if !milestones.has_disk_loss_recovered {
            return Err(super::super::fault::InvariantViolation::MissingMandatoryMilestone("single-member-disk-loss"));
        }
        if !milestones.has_b_to_c_to_b_completed {
            return Err(super::super::fault::InvariantViolation::MissingMandatoryMilestone("b-to-c-to-b-failover"));
        }
        super::super::oracle::verify_ownership_monotonicity(&self.ownership_log)?;
        super::super::oracle::verify_peer_linearizability(Self::actor_id(), &self.acked_writes, &self.nodes)?;
        if let Some(effect_id) = &self.unauthorized_effect_admitted {
            return Err(super::super::fault::InvariantViolation::UnauthorizedEffectBypass {
                actor_id: Self::actor_id().to_string(),
                effect_id: effect_id.clone(),
            });
        }
        Ok(())
    }

    pub(super) fn compute_trace_digest(&self) -> String {
        let mut prefix = Vec::with_capacity(32);
        prefix.extend_from_slice(b"aspen.chaos-trace.v1\0");
        prefix.extend_from_slice(&self.config.seed.to_le_bytes());
        prefix.push(match self.config.cluster_size {
            super::super::types::ClusterSize::ThreeNode => 3,
            super::super::types::ClusterSize::FiveNode => 5,
        });
        super::super::oracle::hash_trace_with_prefix(&prefix, &self.trace)
    }
}
