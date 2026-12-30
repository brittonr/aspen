//! Lease-fenced live cross-ISA portable actor migration for [`ClusterActorRouter`].

use super::digest::MigrationReceiptInput;
use super::digest::blake3_ref;
use super::digest::build_lease;
use super::digest::build_migration_receipt;
use super::error::ClusterRouterError;
use super::portable::PortableActorSnapshotV1;
use super::router::ClusterActorRouter;
use super::router::NodeLocalReplica;
use super::types::ActorExecutionReceipt;
use super::types::ActorSnapshot;
use super::types::ClusterNodeState;
use super::types::CrossIsaMigrationReceiptV1;

/// Inputs for a lease-fenced cross-ISA portable actor transfer with explicit freeze latency.
#[derive(Debug, Clone)]
pub struct PortableTransferRequest<'a> {
    pub actor_id: &'a str,
    pub source_node: &'a str,
    pub target_node: &'a str,
    pub snapshot: PortableActorSnapshotV1,
    pub now_tick: u64,
    pub freeze_latency_micros: u64,
}

impl ClusterActorRouter {
    /// Performs a live, lease-fenced cross-ISA actor migration using an architecture-neutral
    /// [`PortableActorSnapshotV1`] (`x86_64-linux <-> aarch64-linux`).
    ///
    /// Enforces monotonic placement epoch fencing, verifies `PortableActorSnapshotV1` integrity
    /// and `module_blake3` parity fail-closed, preserves idempotency dedup keys across the
    /// migration boundary (ZERO duplicate side effects), and emits a sealed
    /// [`CrossIsaMigrationReceiptV1`].
    pub fn migrate_actor_portable(
        &mut self,
        actor_id: &str,
        source_node: &str,
        target_node: &str,
        snapshot: PortableActorSnapshotV1,
        now_tick: u64,
    ) -> Result<CrossIsaMigrationReceiptV1, ClusterRouterError> {
        // Deterministic logical freeze-latency estimate in microseconds based on linear memory
        // page count and global count (zero ambient wall-clock reads).
        let estimated_micros = u64::from(snapshot.linear_memory_pages)
            .saturating_mul(180)
            .saturating_add((snapshot.globals_canonical.len() as u64).saturating_mul(15))
            .saturating_add(120);
        self.migrate_actor_portable_with_latency(PortableTransferRequest {
            actor_id,
            source_node,
            target_node,
            snapshot,
            now_tick,
            freeze_latency_micros: estimated_micros,
        })
    }

    /// Performs a live, lease-fenced cross-ISA actor migration while recording an explicit
    /// measured `freeze_latency_micros` in the emitted [`CrossIsaMigrationReceiptV1`].
    pub fn migrate_actor_portable_with_latency(
        &mut self,
        request: PortableTransferRequest<'_>,
    ) -> Result<CrossIsaMigrationReceiptV1, ClusterRouterError> {
        let PortableTransferRequest {
            actor_id,
            source_node,
            target_node,
            mut snapshot,
            now_tick,
            freeze_latency_micros,
        } = request;
        self.ensure_not_quarantined(actor_id)?;
        if source_node == target_node {
            return Err(ClusterRouterError::SameSourceAndTargetNode(source_node.to_string()));
        }
        self.require_healthy_node(source_node)?;
        self.require_healthy_node(target_node)?;
        let source_arch = self
            .node_arches
            .get(source_node)
            .copied()
            .ok_or_else(|| ClusterRouterError::UnknownNode(source_node.to_string()))?;
        let target_arch = self
            .node_arches
            .get(target_node)
            .copied()
            .ok_or_else(|| ClusterRouterError::UnknownNode(target_node.to_string()))?;
        let current = self.require_lease(actor_id)?.clone();
        if current.owner_node != source_node {
            return Err(ClusterRouterError::NotLeaseOwner {
                actor_id: actor_id.to_string(),
                presented_node: source_node.to_string(),
                actual_owner: current.owner_node,
            });
        }
        if current.is_expired_at(now_tick) {
            return Err(ClusterRouterError::LeaseExpired {
                actor_id: actor_id.to_string(),
                owner_node: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick,
            });
        }

        let pinned_module = self.actor_modules.get(actor_id).map(String::as_str);
        snapshot.verify(actor_id, pinned_module, Some(source_arch))?;

        let existing_snap = self
            .snapshots
            .get(actor_id)
            .ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        if snapshot.committed_seq < existing_snap.last_seq {
            return Err(ClusterRouterError::StaleSnapshotSequence {
                actor_id: actor_id.to_string(),
                snapshot_seq: snapshot.committed_seq,
                committed_seq: existing_snap.last_seq,
            });
        }

        let new_epoch = current.placement_epoch.checked_add(1).ok_or_else(|| ClusterRouterError::EpochOverflow {
            actor_id: actor_id.to_string(),
        })?;

        // Merge any already-tracked router idempotency keys into the portable snapshot and register
        // all snapshot idempotency keys in `applied_commands` so retries on target_node execute
        // ZERO duplicate side effects.
        let existing_keys: Vec<String> =
            self.applied_commands.keys().filter(|(a, _)| a == actor_id).map(|(_, cmd)| cmd.clone()).collect();
        for key in existing_keys {
            snapshot.idempotency_keys.insert(key);
        }
        snapshot.snapshot_digest = snapshot.compute_digest();

        for cmd_id in &snapshot.idempotency_keys {
            self.applied_commands.entry((actor_id.to_string(), cmd_id.clone())).or_insert_with(|| {
                ActorExecutionReceipt {
                    actor_id: actor_id.to_string(),
                    node_id: source_node.to_string(),
                    placement_epoch: current.placement_epoch,
                    seq: snapshot.committed_seq,
                    command_id: cmd_id.clone(),
                    after_state_ref: snapshot.linear_memory_blake3.clone(),
                    output_ref: snapshot.snapshot_digest.clone(),
                    deduplicated: false,
                }
            });
        }

        // Atomically fence source_node, install verified portable state on target_node, and issue
        // monotonic lease at new_epoch.
        self.set_node_state(source_node, ClusterNodeState::Draining)?;
        self.node_replicas.remove(&(source_node.to_string(), actor_id.to_string()));
        self.actor_modules.insert(actor_id.to_string(), snapshot.module_blake3.clone());
        let next_state_bytes = if existing_snap.state_bytes.is_empty() {
            snapshot.linear_memory.clone()
        } else {
            existing_snap.state_bytes
        };
        let state_ref = blake3_ref(&next_state_bytes);
        self.snapshots.insert(actor_id.to_string(), ActorSnapshot {
            actor_id: actor_id.to_string(),
            last_seq: snapshot.committed_seq,
            state_bytes: next_state_bytes.clone(),
            state_ref,
        });
        self.node_replicas.insert((target_node.to_string(), actor_id.to_string()), NodeLocalReplica {
            last_seq: snapshot.committed_seq,
            state_bytes: next_state_bytes,
        });
        let lease = build_lease(actor_id, target_node, new_epoch, now_tick, self.lease_duration_ticks);
        self.leases.insert(actor_id.to_string(), lease.clone());
        self.set_node_state(source_node, ClusterNodeState::Healthy)?;

        let freeze_latency_ticks = now_tick.saturating_sub(current.granted_tick).min(1);
        let receipt = build_migration_receipt(MigrationReceiptInput {
            actor_id,
            source_node,
            source_arch,
            target_node,
            target_arch,
            previous_epoch: current.placement_epoch,
            new_epoch,
            snapshot: &snapshot,
            freeze_latency_ticks,
            freeze_latency_micros,
            lease,
        });
        self.portable_snapshots.insert(actor_id.to_string(), snapshot);
        self.migration_receipts.push(receipt.clone());
        Ok(receipt)
    }
}
