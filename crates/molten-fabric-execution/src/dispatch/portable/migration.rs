//! Lease-fenced live cross-ISA portable actor migration for [`ClusterActorRouter`].

/// Inputs for a lease-fenced cross-ISA portable actor transfer using estimated freeze latency.
#[derive(Debug, Clone)]
pub struct PortableSnapshotTransfer<'a> {
    pub actor_id: &'a str,
    pub source_node: &'a str,
    pub target_node: &'a str,
    pub snapshot: super::wire::PortableActorSnapshotV1,
    pub now_tick: u64,
}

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

pub(super) fn migrate_actor_portable_with_latency(
    router: &mut super::broker::ClusterActorRouter,
    request: PortableTransferRequest<'_>,
) -> Result<super::types::CrossIsaMigrationReceiptV1, super::fault::ClusterRouterError> {
    let (source_arch, target_arch, current, existing_snap, new_epoch) = validate_portable_transfer(router, &request)?;
    let PortableTransferRequest {
        actor_id,
        source_node,
        target_node,
        mut snapshot,
        now_tick,
        freeze_latency_micros,
    } = request;
    merge_portable_idempotency_keys(
        router,
        SourceActorEpoch {
            actor_id,
            source_node,
            previous_epoch: current.placement_epoch,
        },
        &mut snapshot,
    );

    router.set_node_state(source_node, super::types::ClusterNodeState::Draining)?;
    router.node_replicas.remove(&(source_node.to_string(), actor_id.to_string()));
    router.actor_modules.insert(actor_id.to_string(), snapshot.module_blake3.clone());
    let next_state_bytes = if existing_snap.state_bytes.is_empty() {
        snapshot.linear_memory.clone()
    } else {
        existing_snap.state_bytes
    };
    let state_ref = super::digest::blake3_ref(&next_state_bytes);
    router.snapshots.insert(actor_id.to_string(), super::types::ActorSnapshot {
        actor_id: actor_id.to_string(),
        last_seq: snapshot.committed_seq,
        state_bytes: next_state_bytes.clone(),
        state_ref,
    });
    router
        .node_replicas
        .insert((target_node.to_string(), actor_id.to_string()), super::broker::NodeLocalReplica {
            last_seq: snapshot.committed_seq,
            state_bytes: next_state_bytes,
        });
    let lease = super::digest::build_lease(super::digest::LeaseSpec {
        actor_id,
        owner_node: target_node,
        placement_epoch: new_epoch,
        granted_tick: now_tick,
        lease_span_ticks: router.lease_span_ticks,
    });
    router.leases.insert(actor_id.to_string(), lease.clone());
    router.set_node_state(source_node, super::types::ClusterNodeState::Healthy)?;

    let freeze_ticks = now_tick.saturating_sub(current.granted_tick).min(1);
    let receipt = super::digest::build_migration_receipt(super::digest::MigrationReceiptInput {
        actor_id,
        source_node,
        source_arch,
        target_node,
        target_arch,
        previous_epoch: current.placement_epoch,
        new_epoch,
        snapshot: &snapshot,
        freeze_ticks,
        freeze_latency_micros,
        lease,
    });
    router.portable_snapshots.insert(actor_id.to_string(), snapshot);
    router.migration_receipts.push(receipt.clone());
    debug_assert_eq!(receipt.new_epoch, new_epoch);
    debug_assert!(!receipt.receipt_digest.is_empty());
    Ok(receipt)
}

fn validate_portable_transfer(
    router: &super::broker::ClusterActorRouter,
    request: &PortableTransferRequest<'_>,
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
    let actor_id = request.actor_id;
    let source_node = request.source_node;
    let target_node = request.target_node;
    let snapshot = &request.snapshot;
    let now_tick = request.now_tick;
    router.ensure_not_quarantined(actor_id)?;
    if source_node == target_node {
        return Err(super::fault::ClusterRouterError::SameSourceAndTargetNode(source_node.to_string()));
    }
    router.require_healthy_node(source_node)?;
    router.require_healthy_node(target_node)?;
    let source_arch = router
        .node_arches
        .get(source_node)
        .copied()
        .ok_or_else(|| super::fault::ClusterRouterError::UnknownNode(source_node.to_string()))?;
    let target_arch = router
        .node_arches
        .get(target_node)
        .copied()
        .ok_or_else(|| super::fault::ClusterRouterError::UnknownNode(target_node.to_string()))?;
    let current = router.require_lease(actor_id)?.clone();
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
    let pinned_module = router.actor_modules.get(actor_id).map(String::as_str);
    snapshot.verify(actor_id, pinned_module, Some(source_arch))?;
    let existing_snap = router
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
    debug_assert_ne!(source_node, target_node);
    debug_assert!(new_epoch > current.placement_epoch);
    Ok((source_arch, target_arch, current, existing_snap, new_epoch))
}

struct SourceActorEpoch<'a> {
    actor_id: &'a str,
    source_node: &'a str,
    previous_epoch: u64,
}

fn merge_portable_idempotency_keys(
    router: &mut super::broker::ClusterActorRouter,
    source: SourceActorEpoch<'_>,
    snapshot: &mut super::wire::PortableActorSnapshotV1,
) {
    let SourceActorEpoch {
        actor_id,
        source_node,
        previous_epoch,
    } = source;
    let existing_keys: Vec<String> =
        router.applied_commands.keys().filter(|(a, _)| a == actor_id).map(|(_, cmd)| cmd.clone()).collect();
    for key in existing_keys {
        snapshot.idempotency_keys.insert(key);
    }
    snapshot.snapshot_digest = snapshot.compute_digest();
    let actor_id_owned = actor_id.to_string();
    let source_node_owned = source_node.to_string();
    for cmd_id in &snapshot.idempotency_keys {
        router.applied_commands.entry((actor_id_owned.clone(), cmd_id.clone())).or_insert_with(|| {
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
    debug_assert!(!snapshot.snapshot_digest.is_empty());
    debug_assert!(snapshot.idempotency_keys.len() <= router.applied_commands.len());
}
