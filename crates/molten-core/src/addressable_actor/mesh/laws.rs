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
pub fn validate_committed_actor_placement(
    placement: &super::model::CommittedActorPlacement,
) -> Result<(), super::uri::ActorMeshIssue> {
    if placement.schema != super::model::ACTOR_CLUSTER_PLACEMENT_SCHEMA {
        return Err(super::uri::ActorMeshIssue::SchemaMismatch);
    }
    if !crate::fabric::valid_fabric_token(&placement.owner_node) {
        return Err(super::uri::ActorMeshIssue::MalformedNodeId);
    }
    if !placement.fence.is_valid() {
        return Err(super::uri::ActorMeshIssue::ZeroFenceComponent);
    }
    match &placement.authority {
        super::model::ActorPlacementAuthority::AdvisoryUncommitted { .. } => {
            Err(super::uri::ActorMeshIssue::UncommittedAdvisoryPlacement)
        }
        super::model::ActorPlacementAuthority::CommittedRaft {
            membership_epoch,
            raft_term,
            raft_log_index,
            commit_receipt_ref,
        } => {
            if *membership_epoch == 0 || *raft_term == 0 || *raft_log_index == 0 {
                return Err(super::uri::ActorMeshIssue::ZeroAuthorityEpoch);
            }
            if !crate::fabric::valid_blake3_ref(commit_receipt_ref) {
                return Err(super::uri::ActorMeshIssue::MalformedCommitReceiptRef);
            }
            Ok(())
        }
    }
}

/// Resolves the authoritative Raft-committed placement for `uri`, denying uncommitted advisory
/// records and conflicting owners at equal fences fail-closed.
// r[impl molten.addressable_actor.location_transparent_cluster_mesh]
pub fn resolve_actor_placement<'a>(
    uri: &super::uri::ActorUri,
    placements: &'a [super::model::CommittedActorPlacement],
) -> Result<&'a super::model::CommittedActorPlacement, super::uri::ActorMeshIssue> {
    let mut best: Option<&'a super::model::CommittedActorPlacement> = None;
    for candidate in placements.iter().filter(|entry| &entry.actor_uri == uri) {
        validate_committed_actor_placement(candidate)?;
        match best {
            None => best = Some(candidate),
            Some(current) if candidate.fence > current.fence => best = Some(candidate),
            Some(current) if candidate.fence == current.fence && candidate != current => {
                return Err(super::uri::ActorMeshIssue::ConflictingCommittedPlacement);
            }
            Some(_) => {}
        }
    }
    best.ok_or(super::uri::ActorMeshIssue::PlacementNotFound)
}

/// Enforces exact `(placement_epoch, incarnation_id)` and owner-node fencing fail-closed.
// r[impl molten.addressable_actor.location_transparent_cluster_mesh]
pub fn validate_incarnation_fence(
    authoritative: &super::model::CommittedActorPlacement,
    presented_node: &str,
    presented_fence: super::model::ActorIncarnationFence,
) -> Result<(), super::uri::ActorMeshIssue> {
    validate_committed_actor_placement(authoritative)?;
    if presented_fence.placement_epoch != authoritative.fence.placement_epoch {
        return Err(super::uri::ActorMeshIssue::StalePlacementEpoch {
            expected: authoritative.fence.placement_epoch,
            actual: presented_fence.placement_epoch,
        });
    }
    if presented_fence.incarnation_id != authoritative.fence.incarnation_id {
        return Err(super::uri::ActorMeshIssue::StaleIncarnation {
            expected: authoritative.fence.incarnation_id,
            actual: presented_fence.incarnation_id,
        });
    }
    if presented_node != authoritative.owner_node {
        return Err(super::uri::ActorMeshIssue::OwnerNodeMismatch {
            expected: authoritative.owner_node.clone(),
            actual: presented_node.to_string(),
        });
    }
    Ok(())
}

/// Validates a Raft-fenced failover transition from `previous` to `next`.
// r[impl molten.addressable_actor.location_transparent_cluster_mesh]
pub fn validate_failover_fence_transition(
    transition: super::model::FailoverFenceTransition<'_>,
) -> Result<(), super::uri::ActorMeshIssue> {
    validate_committed_actor_placement(transition.previous)?;
    validate_committed_actor_placement(transition.next)?;
    if transition.previous.actor_uri != transition.next.actor_uri {
        return Err(super::uri::ActorMeshIssue::ActorUriMismatch);
    }
    if !transition.next.fence.supersedes_for_failover(transition.previous.fence) {
        return Err(super::uri::ActorMeshIssue::NonMonotonicFailoverFence);
    }
    Ok(())
}

/// Classifies an incoming invocation key against an already-committed deduplication key.
// r[impl molten.addressable_actor.location_transparent_cluster_mesh]
#[must_use]
pub fn classify_invocation_dedup(comparison: super::model::DedupComparison<'_>) -> super::model::ActorDedupVerdict {
    if comparison.committed.actor_uri != comparison.incoming.actor_uri
        || comparison.committed.logical_request_id != comparison.incoming.logical_request_id
    {
        return super::model::ActorDedupVerdict::Distinct;
    }
    if comparison.committed.payload_ref == comparison.incoming.payload_ref
        && comparison.committed.dedup_ref == comparison.incoming.dedup_ref
    {
        super::model::ActorDedupVerdict::ExactReplay
    } else {
        super::model::ActorDedupVerdict::PayloadConflict
    }
}
