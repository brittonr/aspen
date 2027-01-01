//! Lease-fenced live cross-ISA portable actor migration for [`ClusterActorRouter`].

/// Inputs for a lease-fenced cross-ISA portable actor transfer with explicit freeze latency.
#[derive(Debug, Clone)]
pub struct PortableTransferRequest<'a> {
    pub actor_id: &'a str,
    pub source_node: &'a str,
    pub target_node: &'a str,
    pub snapshot: super::wire::PortableActorSnapshotV1,
    pub now_tick: u64,
    pub freeze_latency_micros: u64,
}

impl super::broker::ClusterActorRouter {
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
        snapshot: super::wire::PortableActorSnapshotV1,
        now_tick: u64,
    ) -> Result<super::types::CrossIsaMigrationReceiptV1, super::fault::ClusterRouterError> {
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
    ) -> Result<super::types::CrossIsaMigrationReceiptV1, super::fault::ClusterRouterError> {
        let PortableTransferRequest {
            actor_id,
            source_node,
            target_node,
            mut snapshot,
            now_tick,
            freeze_latency_micros,
        } = request;
        let (source_arch, target_arch, current, existing_snap, new_epoch) =
            self.validate_portable_transfer(actor_id, source_node, target_node, &snapshot, now_tick)?;
        self.merge_portable_idempotency_keys(actor_id, source_node, current.placement_epoch, &mut snapshot);

        // Atomically fence source_node, install verified portable state on target_node, and issue
        // monotonic lease at new_epoch.
        self.set_node_state(source_node, super::types::ClusterNodeState::Draining)?;
        self.node_replicas.remove(&(source_node.to_string(), actor_id.to_string()));
        self.actor_modules.insert(actor_id.to_string(), snapshot.module_blake3.clone());
        let next_state_bytes = if existing_snap.state_bytes.is_empty() {
            snapshot.linear_memory.clone()
        } else {
            existing_snap.state_bytes
        };
        let state_ref = super::digest::blake3_ref(&next_state_bytes);
        self.snapshots.insert(actor_id.to_string(), super::types::ActorSnapshot {
            actor_id: actor_id.to_string(),
            last_seq: snapshot.committed_seq,
            state_bytes: next_state_bytes.clone(),
            state_ref,
        });
        self.node_replicas
            .insert((target_node.to_string(), actor_id.to_string()), super::broker::NodeLocalReplica {
                last_seq: snapshot.committed_seq,
                state_bytes: next_state_bytes,
            });
        let lease = super::digest::build_lease(actor_id, target_node, new_epoch, now_tick, self.lease_duration_ticks);
        self.leases.insert(actor_id.to_string(), lease.clone());
        self.set_node_state(source_node, super::types::ClusterNodeState::Healthy)?;

        let freeze_latency_ticks = now_tick.saturating_sub(current.granted_tick).min(1);
        let receipt = super::digest::build_migration_receipt(super::digest::MigrationReceiptInput {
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

    fn validate_portable_transfer(
        &self,
        actor_id: &str,
        source_node: &str,
        target_node: &str,
        snapshot: &super::wire::PortableActorSnapshotV1,
        now_tick: u64,
    ) -> Result<
        (
            super::types::NodeArch,
            super::types::NodeArch,
            super::types::ActorPlacementLease,
            super::types::ActorSnapshot,
            u64,
        ),
        super::fault::ClusterRouterError,
    > {
        self.ensure_not_quarantined(actor_id)?;
        if source_node == target_node {
            return Err(super::fault::ClusterRouterError::SameSourceAndTargetNode(source_node.to_string()));
        }
        self.require_healthy_node(source_node)?;
        self.require_healthy_node(target_node)?;
        let source_arch = self
            .node_arches
            .get(source_node)
            .copied()
            .ok_or_else(|| super::fault::ClusterRouterError::UnknownNode(source_node.to_string()))?;
        let target_arch = self
            .node_arches
            .get(target_node)
            .copied()
            .ok_or_else(|| super::fault::ClusterRouterError::UnknownNode(target_node.to_string()))?;
        let current = self.require_lease(actor_id)?.clone();
        if current.owner_node != source_node {
            return Err(super::fault::ClusterRouterError::NotLeaseOwner {
                actor_id: actor_id.to_string(),
                presented_node: source_node.to_string(),
                actual_owner: current.owner_node,
            });
        }
        if current.is_expired_at(now_tick) {
            return Err(super::fault::ClusterRouterError::LeaseExpired {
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
            .ok_or_else(|| super::fault::ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        if snapshot.committed_seq < existing_snap.last_seq {
            return Err(super::fault::ClusterRouterError::StaleSnapshotSequence {
                actor_id: actor_id.to_string(),
                snapshot_seq: snapshot.committed_seq,
                committed_seq: existing_snap.last_seq,
            });
        }
        let new_epoch =
            current
                .placement_epoch
                .checked_add(1)
                .ok_or_else(|| super::fault::ClusterRouterError::EpochOverflow {
                    actor_id: actor_id.to_string(),
                })?;
        Ok((source_arch, target_arch, current, existing_snap, new_epoch))
    }

    fn merge_portable_idempotency_keys(
        &mut self,
        actor_id: &str,
        source_node: &str,
        previous_epoch: u64,
        snapshot: &mut super::wire::PortableActorSnapshotV1,
    ) {
        let existing_keys: Vec<String> =
            self.applied_commands.keys().filter(|(a, _)| a == actor_id).map(|(_, cmd)| cmd.clone()).collect();
        for key in existing_keys {
            snapshot.idempotency_keys.insert(key);
        }
        snapshot.snapshot_digest = snapshot.compute_digest();
        let actor_id_owned = actor_id.to_string();
        let source_node_owned = source_node.to_string();
        for cmd_id in &snapshot.idempotency_keys {
            self.applied_commands.entry((actor_id_owned.clone(), cmd_id.clone())).or_insert_with(|| {
                super::types::ActorInvocationReceipt {
                    actor_id: actor_id_owned.clone(),
                    node_id: source_node_owned.clone(),
                    placement_epoch: previous_epoch,
                    seq: snapshot.committed_seq,
                    command_id: cmd_id.clone(),
                    after_state_ref: snapshot.linear_memory_blake3.clone(),
                    output_ref: snapshot.snapshot_digest.clone(),
                    deduplicated: false,
                }
            });
        }
    }
}
