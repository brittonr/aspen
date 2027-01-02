//! Pure `#![no_std]` validation, placement resolution, incarnation fencing, and
//! deduplication laws for the location-transparent cluster actor mesh.
//!
//! r[impl molten.addressable_actor.location_transparent_cluster_mesh]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Validates that a placement carries Raft-committed authority (denying advisory records
/// fail-closed).
// r[impl molten.addressable_actor.location_transparent_cluster_mesh]
pub fn validate_committed_entity_placement(
    placement: &super::model::CommittedEntityPlacement,
) -> Result<(), super::uri::EntityFabricnetIssue> {
    if placement.schema != super::model::ACTOR_CLUSTER_PLACEMENT_SCHEMA {
        return Err(super::uri::EntityFabricnetIssue::SchemaMismatch);
    }
    if !crate::fabric::valid_fabric_token(&placement.owner_node) {
        return Err(super::uri::EntityFabricnetIssue::MalformedNodeId);
    }
    if !placement.fence.is_valid() {
        return Err(super::uri::EntityFabricnetIssue::ZeroFenceComponent);
    }
    match &placement.authority {
        super::model::EntityPlacementAuthority::AdvisoryUncommitted { .. } => {
            Err(super::uri::EntityFabricnetIssue::UncommittedAdvisoryPlacement)
        }
        super::model::EntityPlacementAuthority::CommittedRaft {
            membership_epoch,
            raft_term,
            raft_log_index,
            commit_receipt_ref,
        } => {
            if *membership_epoch == 0 || *raft_term == 0 || *raft_log_index == 0 {
                return Err(super::uri::EntityFabricnetIssue::ZeroAuthorityEpoch);
            }
            if !crate::fabric::valid_blake3_ref(commit_receipt_ref) {
                return Err(super::uri::EntityFabricnetIssue::MalformedCommitReceiptRef);
            }
            debug_assert_eq!(placement.schema, super::model::ACTOR_CLUSTER_PLACEMENT_SCHEMA);
            debug_assert!(placement.fence.is_valid());
            Ok(())
        }
    }
}

/// Resolves the authoritative Raft-committed placement for `uri`, denying uncommitted advisory
/// records and conflicting owners at equal fences fail-closed.
// r[impl molten.addressable_actor.location_transparent_cluster_mesh]
pub fn resolve_entity_placement<'a>(
    uri: &super::uri::EntityLocator,
    placements: &'a [super::model::CommittedEntityPlacement],
) -> Result<&'a super::model::CommittedEntityPlacement, super::uri::EntityFabricnetIssue> {
    let mut best: Option<&'a super::model::CommittedEntityPlacement> = None;
    for candidate in placements.iter().filter(|entry| &entry.actor_uri == uri) {
        validate_committed_entity_placement(candidate)?;
        match best {
            None => best = Some(candidate),
            Some(current) if candidate.fence > current.fence => best = Some(candidate),
            Some(current) if candidate.fence == current.fence && candidate != current => {
                return Err(super::uri::EntityFabricnetIssue::ConflictingCommittedPlacement);
            }
            Some(_) => {}
        }
    }
    best.ok_or(super::uri::EntityFabricnetIssue::PlacementNotFound)
}

/// Enforces exact `(placement_epoch, incarnation_id)` and owner-node fencing fail-closed.
// r[impl molten.addressable_actor.location_transparent_cluster_mesh]
pub fn validate_incarnation_fence(
    authoritative: &super::model::CommittedEntityPlacement,
    presented_node: &str,
    presented_fence: super::model::EntityIncarnationFence,
) -> Result<(), super::uri::EntityFabricnetIssue> {
    validate_committed_entity_placement(authoritative)?;
    if presented_fence.placement_epoch != authoritative.fence.placement_epoch {
        return Err(super::uri::EntityFabricnetIssue::StalePlacementEpoch {
            expected: authoritative.fence.placement_epoch,
            actual: presented_fence.placement_epoch,
        });
    }
    if presented_fence.incarnation_id != authoritative.fence.incarnation_id {
        return Err(super::uri::EntityFabricnetIssue::StaleIncarnation {
            expected: authoritative.fence.incarnation_id,
            actual: presented_fence.incarnation_id,
        });
    }
    if presented_node != authoritative.owner_node {
        return Err(super::uri::EntityFabricnetIssue::OwnerNodeMismatch {
            expected: authoritative.owner_node.clone(),
            actual: presented_node.to_string(),
        });
    }
    debug_assert_eq!(presented_fence, authoritative.fence);
    debug_assert_eq!(presented_node, authoritative.owner_node);
    Ok(())
}

/// Validates a Raft-fenced failover transition from `previous` to `next`.
// r[impl molten.addressable_actor.location_transparent_cluster_mesh]
pub fn validate_failover_fence_transition(
    transition: super::model::FailoverFenceTransition<'_>,
) -> Result<(), super::uri::EntityFabricnetIssue> {
    validate_committed_entity_placement(transition.previous)?;
    validate_committed_entity_placement(transition.next)?;
    if transition.previous.actor_uri != transition.next.actor_uri {
        return Err(super::uri::EntityFabricnetIssue::ActorUriMismatch);
    }
    if !transition.next.fence.supersedes_for_failover(transition.previous.fence) {
        return Err(super::uri::EntityFabricnetIssue::NonMonotonicFailoverFence);
    }
    Ok(())
}

/// Classifies an incoming invocation key against an already-committed deduplication key.
// r[impl molten.addressable_actor.location_transparent_cluster_mesh]
#[must_use]
pub fn classify_invocation_dedup(comparison: super::model::DedupComparison<'_>) -> super::model::EntityDedupVerdict {
    if comparison.committed.actor_uri != comparison.incoming.actor_uri
        || comparison.committed.logical_request_id != comparison.incoming.logical_request_id
    {
        return super::model::EntityDedupVerdict::Distinct;
    }
    if comparison.committed.payload_ref == comparison.incoming.payload_ref
        && comparison.committed.dedup_ref == comparison.incoming.dedup_ref
    {
        super::model::EntityDedupVerdict::ExactReplay
    } else {
        super::model::EntityDedupVerdict::PayloadConflict
    }
}
