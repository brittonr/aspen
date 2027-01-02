//! Positive and planted negative verification tests for generic `actor://<namespace>/<key>`
//! cluster placement, incarnation fencing, and retry deduplication laws.
//!
//! r[verify molten.addressable_actor.location_transparent_cluster_mesh]

use super::*;

struct PlacementSpec<'a> {
    uri: &'a str,
    owner: &'a str,
    placement_epoch: u64,
    incarnation_id: u64,
}

fn committed_placement(spec: PlacementSpec<'_>) -> CommittedEntityPlacement {
    let PlacementSpec {
        uri,
        owner,
        placement_epoch,
        incarnation_id,
    } = spec;
    CommittedEntityPlacement {
        schema: ACTOR_CLUSTER_PLACEMENT_SCHEMA.to_string(),
        actor_uri: EntityLocator::parse(uri).expect("valid actor uri"),
        owner_node: owner.to_string(),
        fence: EntityIncarnationFence {
            placement_epoch,
            incarnation_id,
        },
        authority: EntityPlacementAuthority::CommittedRaft {
            membership_epoch: placement_epoch,
            raft_term: 2,
            raft_log_index: placement_epoch.saturating_mul(10),
            commit_receipt_ref: reference(&format!("raft-commit-{owner}-{placement_epoch}")),
        },
    }
}

#[test]
fn generic_entity_uri_parses_arbitrary_namespaces_and_rejects_malformed_inputs() {
    let orders = EntityLocator::parse("actor://orders/cart-42").expect("orders uri");
    assert_eq!(orders.namespace(), "orders");
    assert_eq!(orders.key(), "cart-42");
    assert_eq!(orders.canonical_uri(), "actor://orders/cart-42");
    assert!(orders.uri_ref().starts_with("blake3:"));

    let nested = EntityLocator::parse("actor://workflows/tenant-a/run:99").expect("nested key uri");
    assert_eq!(nested.namespace(), "workflows");
    assert_eq!(nested.key(), "tenant-a/run:99");
    let projected = nested.to_actor_key(&reference("ns-workflows")).expect("actor key");
    assert!(validate_entity_key(&projected).is_empty());

    // Planted negative cases: wrong scheme, missing key, path traversal, uppercase namespace.
    assert_eq!(EntityLocator::parse("http://orders/cart-42"), Err(EntityFabricnetIssue::MalformedActorUri));
    assert_eq!(EntityLocator::parse("actor://orders"), Err(EntityFabricnetIssue::MalformedActorUri));
    assert_eq!(EntityLocator::parse("actor://Orders/cart-42"), Err(EntityFabricnetIssue::MalformedNamespace));
    assert_eq!(EntityLocator::parse("actor://orders/../secret"), Err(EntityFabricnetIssue::MalformedKey));
    assert_eq!(EntityLocator::parse("actor://orders/cart//42"), Err(EntityFabricnetIssue::MalformedKey));
    assert_eq!(EntityLocator::parse("actor://orders/cart-42?x=1"), Err(EntityFabricnetIssue::MalformedKey));
}

#[test]
fn placement_resolution_accepts_highest_committed_fence_and_denies_advisory_or_conflicting() {
    let uri = EntityLocator::parse("actor://orders/cart-42").expect("uri");
    let p1 = committed_placement(PlacementSpec {
        uri: "actor://orders/cart-42",
        owner: "node-b",
        placement_epoch: 1,
        incarnation_id: 1,
    });
    let p2 = committed_placement(PlacementSpec {
        uri: "actor://orders/cart-42",
        owner: "node-c",
        placement_epoch: 2,
        incarnation_id: 2,
    });

    let placements = [p1.clone(), p2.clone()];
    let resolved = resolve_entity_placement(&uri, &placements).expect("resolved");
    assert_eq!(resolved.owner_node, "node-c");
    assert_eq!(resolved.fence, EntityIncarnationFence {
        placement_epoch: 2,
        incarnation_id: 2,
    });

    // Failover transition validation accepts strictly advancing (epoch, incarnation).
    assert!(
        validate_failover_fence_transition(FailoverFenceTransition {
            previous: &p1,
            next: &p2
        })
        .is_ok()
    );

    // Planted negative: advisory uncommitted placement MUST be denied fail-closed.
    let advisory = CommittedEntityPlacement {
        schema: ACTOR_CLUSTER_PLACEMENT_SCHEMA.to_string(),
        actor_uri: uri.clone(),
        owner_node: "node-c".to_string(),
        fence: EntityIncarnationFence {
            placement_epoch: 3,
            incarnation_id: 3,
        },
        authority: EntityPlacementAuthority::AdvisoryUncommitted {
            source_node_id: "node-a".to_string(),
            observed_epoch_hint: 3,
        },
    };
    assert_eq!(
        validate_committed_entity_placement(&advisory),
        Err(EntityFabricnetIssue::UncommittedAdvisoryPlacement)
    );
    assert_eq!(
        resolve_entity_placement(&uri, &[p2.clone(), advisory]),
        Err(EntityFabricnetIssue::UncommittedAdvisoryPlacement)
    );

    // Planted negative: conflicting committed owners at the same fence deny fail-closed.
    let conflicting = committed_placement(PlacementSpec {
        uri: "actor://orders/cart-42",
        owner: "node-a",
        placement_epoch: 2,
        incarnation_id: 2,
    });
    assert_eq!(
        resolve_entity_placement(&uri, &[p2, conflicting]),
        Err(EntityFabricnetIssue::ConflictingCommittedPlacement)
    );
}

#[test]
fn incarnation_fence_and_dedup_key_reject_stale_writes_and_payload_conflicts() {
    let p2 = committed_placement(PlacementSpec {
        uri: "actor://orders/cart-42",
        owner: "node-c",
        placement_epoch: 2,
        incarnation_id: 3,
    });

    assert!(
        validate_incarnation_fence(&p2, "node-c", EntityIncarnationFence {
            placement_epoch: 2,
            incarnation_id: 3,
        })
        .is_ok()
    );

    // Planted negative: stale placement epoch denied.
    assert_eq!(
        validate_incarnation_fence(&p2, "node-b", EntityIncarnationFence {
            placement_epoch: 1,
            incarnation_id: 3,
        }),
        Err(EntityFabricnetIssue::StalePlacementEpoch { expected: 2, actual: 1 })
    );

    // Planted negative: stale incarnation within same epoch denied.
    assert_eq!(
        validate_incarnation_fence(&p2, "node-c", EntityIncarnationFence {
            placement_epoch: 2,
            incarnation_id: 2,
        }),
        Err(EntityFabricnetIssue::StaleIncarnation { expected: 3, actual: 2 })
    );

    // Planted negative: wrong owner node at matching fence denied.
    assert_eq!(
        validate_incarnation_fence(&p2, "node-b", EntityIncarnationFence {
            placement_epoch: 2,
            incarnation_id: 3,
        }),
        Err(EntityFabricnetIssue::OwnerNodeMismatch {
            expected: "node-c".to_string(),
            actual: "node-b".to_string(),
        })
    );

    // Deterministic retry deduplication key & payload conflict detection.
    let uri = EntityLocator::parse("actor://orders/cart-42").expect("uri");
    let k1 = EntityInvocationDedupKey::derive(&uri, "req-1", b"add-item:sku-7").expect("dedup key 1");
    let k1_retry = EntityInvocationDedupKey::derive(&uri, "req-1", b"add-item:sku-7").expect("dedup key retry");
    let k1_mutated = EntityInvocationDedupKey::derive(&uri, "req-1", b"add-item:sku-9").expect("dedup key mutated");
    let k2 = EntityInvocationDedupKey::derive(&uri, "req-2", b"add-item:sku-7").expect("dedup key 2");

    assert_eq!(k1, k1_retry);
    assert_eq!(
        classify_invocation_dedup(DedupComparison {
            committed: &k1,
            incoming: &k1_retry,
        }),
        EntityDedupVerdict::ExactReplay
    );
    assert_eq!(
        classify_invocation_dedup(DedupComparison {
            committed: &k1,
            incoming: &k1_mutated,
        }),
        EntityDedupVerdict::PayloadConflict
    );
    assert_eq!(
        classify_invocation_dedup(DedupComparison {
            committed: &k1,
            incoming: &k2,
        }),
        EntityDedupVerdict::Distinct
    );
}
