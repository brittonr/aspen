//! Heterogeneous 5-node cross-ISA simulation state, fenced commits, and portable migration.

use super::super::error::InvariantViolation;
use super::super::network::ReplicationContext;
use super::super::network::SimNetwork;
use super::super::network::replicate_to_quorum;
use super::super::store::AckedWrite;
use super::super::store::ActiveOwnershipObservation;
use super::super::store::ReplicatedEntry;
use super::super::store::SimLease;
use super::super::store::SimNode;
use super::super::store::catch_up_node;
use super::super::types::ChaosFaultStats;
use super::super::types::ChaosTraceEvent;
use super::super::types::ClusterSize;
use super::super::types::CrossIsaFleetConfig;
use super::super::types::CrossIsaMigrationHop;
use super::super::types::HETEROGENEOUS_FLEET_5;
use super::super::types::SimNodeArch;
use super::super::types::SplitMix64;
use super::snapshot::SimPortableSnapshot;
use super::snapshot::SnapshotSealInput;

pub(super) struct CrossIsaChaosSim {
    pub(super) config: CrossIsaFleetConfig,
    pub(super) rng: SplitMix64,
    pub(super) tick: u64,
    pub(super) nodes: Vec<SimNode>,
    pub(super) node_arches: Vec<SimNodeArch>,
    pub(super) network: SimNetwork,
    pub(super) lease: SimLease,
    pub(super) module_blake3: String,
    pub(super) next_seq: u64,
    pub(super) acked_writes: Vec<AckedWrite>,
    pub(super) side_effect_ledger: Vec<(String, String)>,
    pub(super) ownership_log: Vec<ActiveOwnershipObservation>,
    pub(super) migrations: Vec<CrossIsaMigrationHop>,
    pub(super) trace: Vec<ChaosTraceEvent>,
    pub(super) stats: ChaosFaultStats,
    pub(super) unauthorized_effect_admitted: Option<String>,
    pub(super) snapshot_corruption: Option<InvariantViolation>,
}

impl CrossIsaChaosSim {
    pub(super) fn new(config: CrossIsaFleetConfig) -> Self {
        let mut nodes = Vec::with_capacity(HETEROGENEOUS_FLEET_5.len());
        let mut node_arches = Vec::with_capacity(HETEROGENEOUS_FLEET_5.len());
        for (name, arch) in HETEROGENEOUS_FLEET_5 {
            nodes.push(SimNode::new(name.to_string()));
            node_arches.push(arch);
        }
        Self {
            config,
            rng: SplitMix64::new(config.seed),
            tick: 0,
            nodes,
            node_arches,
            network: SimNetwork::default(),
            lease: SimLease {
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
            stats: ChaosFaultStats::default(),
            unauthorized_effect_admitted: None,
            snapshot_corruption: None,
        }
    }

    pub(super) fn actor_id() -> &'static str {
        "actor-portable-wasm"
    }

    pub(super) fn record_trace(&mut self, kind: &'static str, node_idx: usize, epoch: u64, seq: u64, state_value: i64) {
        let node = self.nodes[node_idx].name.clone();
        self.trace.push(ChaosTraceEvent {
            tick: self.tick,
            kind,
            node,
            actor_id: Self::actor_id().to_string(),
            epoch,
            seq,
            state_value,
        });
    }

    pub(super) fn record_ownership(&mut self, node_idx: usize, epoch: u64) {
        self.ownership_log.push(ActiveOwnershipObservation {
            tick: self.tick,
            actor_id: Self::actor_id().to_string(),
            owner: self.nodes[node_idx].name.clone(),
            epoch,
        });
    }

    pub(super) fn catch_up_node_from_quorum(&mut self, target_idx: usize) {
        catch_up_node(&mut self.nodes, target_idx);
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
            self.record_trace("stale-epoch-rejected", owner_idx, presented_epoch, self.next_seq, 0);
            return false;
        }
        if self.tick >= self.lease.expires_at {
            self.lease.expires_at = self.tick.saturating_add(self.config.lease_ticks);
        }
        let is_already_applied = self.nodes[owner_idx].durable.applied_commands.contains(&command_id);
        if is_already_applied && !allow_dup_probe {
            self.stats.duplicate_commands_suppressed = self.stats.duplicate_commands_suppressed.saturating_add(1);
            let cur = self.nodes[owner_idx].durable.current_value(Self::actor_id());
            self.record_trace("duplicate-suppressed", owner_idx, presented_epoch, self.next_seq, cur);
            return true;
        }

        self.record_ownership(owner_idx, presented_epoch);
        self.side_effect_ledger.push((command_id.clone(), self.nodes[owner_idx].name.clone()));
        let prior = self.nodes[owner_idx].durable.current_value(Self::actor_id());
        let after = prior.wrapping_add(delta);
        self.next_seq = self.next_seq.saturating_add(1);
        let seq = self.next_seq;
        let entry = ReplicatedEntry {
            seq,
            epoch: presented_epoch,
            command_id: command_id.clone(),
            actor_id: Self::actor_id().to_string(),
            delta,
            after_value: after,
        };
        let _ = self.nodes[owner_idx].durable.apply_entry(entry);
        self.nodes[owner_idx].volatile_dirty_buffer.push(command_id.clone());

        let mut ctx = ReplicationContext {
            nodes: &mut self.nodes,
            network: &mut self.network,
            tick: &mut self.tick,
            rng: &mut self.rng,
            stats: &mut self.stats,
        };
        replicate_to_quorum(&mut ctx, owner_idx, seq, ClusterSize::FiveNode.quorum());
        self.acked_writes.push(AckedWrite {
            seq,
            command_id,
            delta,
            expected_after_value: after,
        });
        self.record_trace("write-committed", owner_idx, presented_epoch, seq, after);
        true
    }

    pub(super) fn migrate_portable(
        &mut self,
        source_idx: usize,
        target_idx: usize,
        corrupt_snapshot: bool,
    ) -> Result<(), InvariantViolation> {
        let source_val = self.nodes[source_idx].durable.current_value(Self::actor_id());
        let source_seq = self.nodes[source_idx].durable.last_seq();
        let keys = self.nodes[source_idx].durable.applied_commands.clone();
        let mut snapshot = SimPortableSnapshot::seal(SnapshotSealInput {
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
            return Err(InvariantViolation::LinearizabilityViolation {
                actor_id: Self::actor_id().to_string(),
                detail: "target node state diverged from verified portable snapshot".into(),
            });
        }

        self.tick = self.tick.saturating_add(1);
        let new_epoch = self.lease.epoch.saturating_add(1);
        self.lease = SimLease {
            owner: target_idx,
            epoch: new_epoch,
            expires_at: self.tick.saturating_add(self.config.lease_ticks),
        };
        self.record_ownership(target_idx, new_epoch);
        self.record_trace("cross-isa-migrate", target_idx, new_epoch, source_seq, verified_val);
        self.migrations.push(CrossIsaMigrationHop {
            from_node: self.nodes[source_idx].name.clone(),
            from_arch: self.node_arches[source_idx],
            to_node: self.nodes[target_idx].name.clone(),
            to_arch: self.node_arches[target_idx],
            new_epoch,
            committed_seq: source_seq,
            snapshot_digest: snapshot.snapshot_digest,
        });
        Ok(())
    }
}
