//! Heterogeneous 5-node cross-ISA simulation state, fenced commits, and portable migration.

pub(super) struct CrossIsaChaosSim {
    pub(super) config: super::super::types::CrossIsaFleetConfig,
    pub(super) rng: super::super::types::SplitMix64,
    pub(super) tick: u64,
    pub(super) nodes: Vec<super::super::journal::SimNode>,
    pub(super) node_arches: Vec<super::super::types::SimNodeArch>,
    pub(super) network: super::super::fabric::SimNetwork,
    pub(super) lease: super::super::journal::SimLease,
    pub(super) module_blake3: String,
    pub(super) next_seq: u64,
    pub(super) acked_writes: Vec<super::super::journal::AckedWrite>,
    pub(super) side_effect_ledger: Vec<(String, String)>,
    pub(super) ownership_log: Vec<super::super::journal::ActiveOwnershipObservation>,
    pub(super) migrations: Vec<super::super::types::CrossIsaMigrationHop>,
    pub(super) trace: Vec<super::super::types::ChaosTraceEvent>,
    pub(super) stats: super::super::types::ChaosFaultStats,
    pub(super) unauthorized_effect_admitted: Option<String>,
    pub(super) snapshot_corruption: Option<super::super::fault::InvariantViolation>,
}

pub(super) struct MigrationRoute {
    pub(super) source_idx: usize,
    pub(super) target_idx: usize,
}

impl CrossIsaChaosSim {
    pub(super) fn new(config: super::super::types::CrossIsaFleetConfig) -> Self {
        let nodes: Vec<_> = super::super::types::HETEROGENEOUS_FLEET_5
            .iter()
            .map(|(name, _)| super::super::journal::SimNode::new((*name).to_string()))
            .collect();
        let node_arches: Vec<_> = super::super::types::HETEROGENEOUS_FLEET_5.iter().map(|(_, arch)| *arch).collect();
        debug_assert_eq!(nodes.len(), node_arches.len());
        debug_assert_eq!(nodes.len(), 5);
        Self {
            config,
            rng: super::super::types::SplitMix64::new(config.seed),
            tick: 0,
            nodes,
            node_arches,
            network: super::super::fabric::SimNetwork::default(),
            lease: super::super::journal::SimLease {
                owner: 1, // aspen1 (x86_64-linux)
                epoch: 1,
                expires_at: config.lease_ticks,
            },
            module_blake3: molten_preserves_shell::content_ref_from_bytes(b"aspen.wasm-portable-actor.v1"),
            next_seq: 0,
            acked_writes: Vec::new(),
            side_effect_ledger: Vec::new(),
            ownership_log: Vec::new(),
            migrations: Vec::new(),
            trace: Vec::new(),
            stats: super::super::types::ChaosFaultStats::default(),
            unauthorized_effect_admitted: None,
            snapshot_corruption: None,
        }
    }

    pub(super) fn actor_id() -> &'static str {
        "actor-portable-wasm"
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
        allow_dup_probe: bool,
    ) -> bool {
        if presented_epoch != self.lease.epoch || owner_idx != self.lease.owner || !self.nodes[owner_idx].alive {
            self.stats.stale_epoch_rejections = self.stats.stale_epoch_rejections.saturating_add(1);
            self.trace.push(super::super::oracle::build_trace_event(super::super::oracle::TraceEventInput {
                tick: self.tick,
                kind: "stale-epoch-rejected",
                node: &self.nodes[owner_idx].name,
                actor_id: Self::actor_id(),
                epoch: presented_epoch,
                seq: self.next_seq,
                state_value: 0,
            }));
            return false;
        }
        if self.tick >= self.lease.expires_at {
            self.lease.expires_at = self.tick.saturating_add(self.config.lease_ticks);
        }
        let is_already_applied = self.nodes[owner_idx].durable.applied_commands.contains(&command_id);
        if is_already_applied && !allow_dup_probe {
            self.stats.duplicate_commands_suppressed = self.stats.duplicate_commands_suppressed.saturating_add(1);
            let cur = self.nodes[owner_idx].durable.current_value(Self::actor_id());
            self.trace.push(super::super::oracle::build_trace_event(super::super::oracle::TraceEventInput {
                tick: self.tick,
                kind: "duplicate-suppressed",
                node: &self.nodes[owner_idx].name,
                actor_id: Self::actor_id(),
                epoch: presented_epoch,
                seq: self.next_seq,
                state_value: cur,
            }));
            return true;
        }
        self.apply_and_replicate_write(owner_idx, presented_epoch, command_id, delta);
        debug_assert_eq!(owner_idx, self.lease.owner);
        debug_assert_eq!(presented_epoch, self.lease.epoch);
        true
    }

    fn apply_and_replicate_write(&mut self, owner_idx: usize, presented_epoch: u64, command_id: String, delta: i64) {
        self.record_ownership(owner_idx, presented_epoch);
        self.side_effect_ledger.push((command_id.clone(), self.nodes[owner_idx].name.clone()));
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
        super::super::fabric::replicate_to_quorum(
            &mut ctx,
            owner_idx,
            seq,
            super::super::types::ClusterSize::FiveNode.quorum(),
        );
        self.acked_writes.push(super::super::journal::AckedWrite {
            seq,
            command_id,
            delta,
            expected_after_value: after,
        });
        self.trace.push(super::super::oracle::build_trace_event(super::super::oracle::TraceEventInput {
            tick: self.tick,
            kind: "write-committed",
            node: &self.nodes[owner_idx].name,
            actor_id: Self::actor_id(),
            epoch: presented_epoch,
            seq,
            state_value: after,
        }));
        debug_assert_eq!(self.trace.last().map(|e| e.seq), Some(seq));
        debug_assert_eq!(self.acked_writes.last().map(|w| w.seq), Some(seq));
    }

    pub(super) fn migrate_portable(
        &mut self,
        route: MigrationRoute,
        corrupt_snapshot: bool,
    ) -> Result<(), super::super::fault::InvariantViolation> {
        let MigrationRoute { source_idx, target_idx } = route;
        let source_val = self.nodes[source_idx].durable.current_value(Self::actor_id());
        let source_seq = self.nodes[source_idx].durable.last_seq();
        let keys = self.nodes[source_idx].durable.applied_commands.clone();
        let mut snapshot = super::checkpoint::SimPortableSnapshot::seal(super::checkpoint::SnapshotSealInput {
            actor_id: Self::actor_id(),
            source_arch: self.node_arches[source_idx],
            module_blake3: &self.module_blake3,
            committed_seq: source_seq,
            state_value: source_val,
            idempotency_keys: keys,
        });
        if corrupt_snapshot && let Some(first) = snapshot.linear_memory_le.first_mut() {
            *first ^= 0xff;
        }
        let verified_val = snapshot.verify(&self.module_blake3)?;

        // Catch up target durable log + verify exact portable snapshot value parity.
        let donor = self.nodes[source_idx].durable.clone();
        self.nodes[target_idx].durable.install_snapshot_and_log(&donor);
        if self.nodes[target_idx].durable.current_value(Self::actor_id()) != verified_val {
            return Err(super::super::fault::InvariantViolation::LinearizabilityViolation {
                actor_id: Self::actor_id().to_string(),
                detail: "target node state diverged from verified portable snapshot".into(),
            });
        }

        self.tick = self.tick.saturating_add(1);
        let new_epoch = self.lease.epoch.saturating_add(1);
        self.lease = super::super::journal::SimLease {
            owner: target_idx,
            epoch: new_epoch,
            expires_at: self.tick.saturating_add(self.config.lease_ticks),
        };
        self.record_ownership(target_idx, new_epoch);
        self.trace.push(super::super::oracle::build_trace_event(super::super::oracle::TraceEventInput {
            tick: self.tick,
            kind: "cross-isa-migrate",
            node: &self.nodes[target_idx].name,
            actor_id: Self::actor_id(),
            epoch: new_epoch,
            seq: source_seq,
            state_value: verified_val,
        }));
        self.migrations.push(super::super::types::CrossIsaMigrationHop {
            from_node: self.nodes[source_idx].name.clone(),
            from_arch: self.node_arches[source_idx],
            to_node: self.nodes[target_idx].name.clone(),
            to_arch: self.node_arches[target_idx],
            new_epoch,
            committed_seq: source_seq,
            snapshot_digest: snapshot.snapshot_digest,
        });
        debug_assert_eq!(self.lease.owner, target_idx);
        debug_assert_eq!(self.lease.epoch, new_epoch);
        Ok(())
    }
}
