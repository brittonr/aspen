//! Raft-committed epoch admission, generic `actor://<namespace>/<key>` placement
//! resolution, dormant snapshot sleep/wake, and snapshot integrity helpers.
//!
//! r[impl molten.addressable_actor.location_transparent_cluster_mesh]
//! r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

pub(in super::super) fn commit_membership_epoch(
    router: &mut super::super::broker::ClusterActorRouter,
    token: molten_core::fabric_membership::CommittedEpochToken,
) -> Result<(), super::super::fault::ClusterRouterError> {
    molten_core::fabric_membership::validate_committed_epoch_token(&token).map_err(|issue| {
        super::super::fault::ClusterRouterError::InvalidCommittedEpoch {
            reason: format!("{issue:?}"),
        }
    })?;
    if let Some(previous) = &router.committed_epoch {
        molten_core::fabric_membership::validate_committed_epoch_advance(
            molten_core::fabric_membership::CommittedEpochAdvance { previous, next: &token },
        )
        .map_err(|issue| super::super::fault::ClusterRouterError::InvalidCommittedEpoch {
            reason: format!("{issue:?}"),
        })?;
    }
    for node in &token.active_nodes {
        router.nodes.entry(node.clone()).or_insert(super::super::types::ClusterNodeState::Healthy);
        router.node_arches.entry(node.clone()).or_insert(super::super::types::NodeArch::X86_64Linux);
    }
    for node in &token.unavailable_nodes {
        router.nodes.insert(node.clone(), super::super::types::ClusterNodeState::Crashed);
        router.node_replicas.retain(|(n, _), _| n != node);
    }
    router.committed_epoch = Some(token);
    debug_assert!(router.committed_epoch.is_some());
    debug_assert!(!router.nodes.is_empty());
    Ok(())
}

pub(in super::super) fn admit_committed_actor(
    router: &mut super::super::broker::ClusterActorRouter,
    placement: molten_core::addressable_actor::CommittedEntityPlacement,
    initial_state: Vec<u8>,
    now_tick: u64,
) -> Result<super::super::types::ActorPlacementLease, super::super::fault::ClusterRouterError> {
    let canonical_uri = placement.actor_uri.canonical_uri();
    molten_core::addressable_actor::validate_committed_entity_placement(&placement)
        .map_err(|issue| map_routing_issue(&canonical_uri, issue))?;
    verify_owner_active_in_epoch(router, &placement)?;
    if router.leases.contains_key(&canonical_uri) {
        return Err(super::super::fault::ClusterRouterError::ActorAlreadyPlaced(canonical_uri));
    }
    router.require_healthy_node(&placement.owner_node)?;

    let state_ref = super::super::digest::blake3_ref(&initial_state);
    let lease = super::super::digest::build_lease(super::super::digest::LeaseSpec {
        actor_id: &canonical_uri,
        owner_node: &placement.owner_node,
        placement_epoch: placement.fence.placement_epoch,
        granted_tick: now_tick,
        lease_span_ticks: router.lease_span_ticks,
    });
    router.leases.insert(canonical_uri.clone(), lease.clone());
    router.initial_states.insert(canonical_uri.clone(), initial_state.clone());
    router.committed_logs.insert(canonical_uri.clone(), Vec::new());
    router.snapshots.insert(canonical_uri.clone(), super::super::types::ActorSnapshot {
        actor_id: canonical_uri.clone(),
        last_seq: 0,
        state_bytes: initial_state.clone(),
        state_ref,
    });
    router.node_replicas.insert(
        (placement.owner_node.clone(), canonical_uri.clone()),
        super::super::broker::NodeLocalReplica {
            last_seq: 0,
            state_bytes: initial_state,
        },
    );
    router.actor_placements.insert(canonical_uri, placement);
    debug_assert!(!lease.fence_digest.is_empty());
    debug_assert!(router.leases.contains_key(&lease.actor_id));
    Ok(lease)
}

pub(in super::super) fn resolve_actor_owner<'a>(
    router: &'a super::super::broker::ClusterActorRouter,
    actor_uri: &str,
) -> Result<&'a molten_core::addressable_actor::CommittedEntityPlacement, super::super::fault::ClusterRouterError> {
    let uri = parse_uri_or_err(actor_uri)?;
    let canonical = uri.canonical_uri();
    let placement = router
        .actor_placements
        .get(&canonical)
        .ok_or_else(|| super::super::fault::ClusterRouterError::UnknownActor(canonical.clone()))?;
    molten_core::addressable_actor::validate_committed_entity_placement(placement)
        .map_err(|issue| map_routing_issue(&canonical, issue))?;
    Ok(placement)
}

pub(in super::super) fn sleep_actor_dormant(
    router: &mut super::super::broker::ClusterActorRouter,
    actor_uri: &str,
) -> Result<super::super::types::ActorSnapshot, super::super::fault::ClusterRouterError> {
    let placement = resolve_actor_owner(router, actor_uri)?.clone();
    let canonical = placement.actor_uri.canonical_uri();
    router.ensure_not_quarantined(&canonical)?;
    let snapshot = verify_durable_snapshot(router, &canonical)?;
    router.node_replicas.remove(&(placement.owner_node, canonical.clone()));
    router.dormant_actors.insert(canonical);
    Ok(snapshot)
}

pub(in super::super) fn wake_dormant_actor(
    router: &mut super::super::broker::ClusterActorRouter,
    actor_uri: &str,
) -> Result<super::types::DormantWakeReceipt, super::super::fault::ClusterRouterError> {
    let mut placement = resolve_actor_owner(router, actor_uri)?.clone();
    let canonical = placement.actor_uri.canonical_uri();
    router.ensure_not_quarantined(&canonical)?;
    router.require_healthy_node(&placement.owner_node)?;
    let snapshot = verify_durable_snapshot(router, &canonical)?;
    let next_fence =
        placement
            .fence
            .next_rewake()
            .ok_or_else(|| super::super::fault::ClusterRouterError::EpochOverflow {
                actor_id: canonical.clone(),
            })?;
    placement.fence = next_fence;
    router.actor_placements.insert(canonical.clone(), placement.clone());
    router.node_replicas.insert(
        (placement.owner_node.clone(), canonical.clone()),
        super::super::broker::NodeLocalReplica {
            last_seq: snapshot.last_seq,
            state_bytes: snapshot.state_bytes,
        },
    );
    router.dormant_actors.remove(&canonical);
    debug_assert!(!router.dormant_actors.contains(&canonical));
    debug_assert!(next_fence.incarnation_id > 0);
    Ok(super::types::DormantWakeReceipt {
        actor_uri: canonical,
        owner_node: placement.owner_node,
        placement_epoch: next_fence.placement_epoch,
        incarnation_id: next_fence.incarnation_id,
        restored_seq: snapshot.last_seq,
        verified_snapshot_ref: snapshot.state_ref,
    })
}

pub(in super::super) fn record_uncertain_post_effect(
    router: &mut super::super::broker::ClusterActorRouter,
    input: super::types::UncertainEffectInput<'_>,
) -> Result<(), super::super::fault::ClusterRouterError> {
    let uri = parse_uri_or_err(input.actor_uri)?;
    let canonical = uri.canonical_uri();
    let _ = resolve_actor_owner(router, &canonical)?;
    router.uncertain_effects.insert(
        (canonical.clone(), input.logical_request_id.to_string()),
        super::types::UncertainEffectRecord {
            actor_uri: canonical,
            logical_request_id: input.logical_request_id.to_string(),
            effect_ref: input.effect_ref.to_string(),
        },
    );
    Ok(())
}

pub(super) fn require_committed_epoch(
    router: &super::super::broker::ClusterActorRouter,
) -> Result<&molten_core::fabric_membership::CommittedEpochToken, super::super::fault::ClusterRouterError> {
    router
        .committed_epoch
        .as_ref()
        .ok_or(super::super::fault::ClusterRouterError::CommittedMembershipEpochRequired)
}

pub(super) fn verify_owner_active_in_epoch(
    router: &super::super::broker::ClusterActorRouter,
    placement: &molten_core::addressable_actor::CommittedEntityPlacement,
) -> Result<(), super::super::fault::ClusterRouterError> {
    let epoch = require_committed_epoch(router)?;
    molten_core::fabric_membership::verify_committed_owner_incarnation(
        molten_core::fabric_membership::OwnerIncarnationCheck {
            token: epoch,
            owner_node: &placement.owner_node,
            expected_placement_epoch: placement.fence.placement_epoch,
            expected_incarnation_id: placement.fence.incarnation_id,
            presented_placement_epoch: placement.fence.placement_epoch,
            presented_incarnation_id: placement.fence.incarnation_id,
        },
    )
    .map_err(|issue| super::super::fault::ClusterRouterError::InvalidCommittedEpoch {
        reason: format!("{issue:?}"),
    })
}

pub(super) fn verify_durable_snapshot(
    router: &super::super::broker::ClusterActorRouter,
    canonical_uri: &str,
) -> Result<super::super::types::ActorSnapshot, super::super::fault::ClusterRouterError> {
    let snapshot = router
        .snapshots
        .get(canonical_uri)
        .ok_or_else(|| super::super::fault::ClusterRouterError::UnknownActor(canonical_uri.to_string()))?
        .clone();
    let actual_ref = super::super::digest::blake3_ref(&snapshot.state_bytes);
    if actual_ref != snapshot.state_ref {
        return Err(super::super::fault::ClusterRouterError::SnapshotIntegrityMismatch {
            actor_uri: canonical_uri.to_string(),
            expected_ref: snapshot.state_ref,
            actual_ref,
        });
    }
    Ok(snapshot)
}

pub(super) fn parse_uri_or_err(
    raw: &str,
) -> Result<molten_core::addressable_actor::EntityLocator, super::super::fault::ClusterRouterError> {
    molten_core::addressable_actor::EntityLocator::parse(raw).map_err(|issue| {
        super::super::fault::ClusterRouterError::InvalidActorUri {
            uri: raw.to_string(),
            reason: issue.code().to_string(),
        }
    })
}

pub(super) fn map_routing_issue(
    actor_uri: &str,
    issue: molten_core::addressable_actor::EntityFabricnetIssue,
) -> super::super::fault::ClusterRouterError {
    match issue {
        molten_core::addressable_actor::EntityFabricnetIssue::UncommittedAdvisoryPlacement => {
            super::super::fault::ClusterRouterError::UncommittedAdvisoryPlacement {
                actor_uri: actor_uri.to_string(),
                reason: issue.code().to_string(),
            }
        }
        other => super::super::fault::ClusterRouterError::InvalidActorUri {
            uri: actor_uri.to_string(),
            reason: other.code().to_string(),
        },
    }
}
