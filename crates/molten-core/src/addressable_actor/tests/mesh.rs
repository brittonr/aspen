//! Positive and planted negative verification tests for generic `actor://<namespace>/<key>`
//! cluster placement, incarnation fencing, and retry deduplication laws.
//!
//! r[verify molten.addressable_actor.location_transparent_cluster_mesh]

use super::*;

fn committed_placement(uri: &str, owner: &str, placement_epoch: u64, incarnation_id: u64) -> CommittedActorPlacement {
    CommittedActorPlacement {
        schema: ACTOR_CLUSTER_PLACEMENT_SCHEMA.to_string(),
        actor_uri: ActorUri::parse(uri).expect("valid actor uri"),
        owner_node: owner.to_string(),
        fence: ActorIncarnationFence {
            placement_epoch,
            incarnation_id,
        },
        authority: ActorPlacementAuthority::CommittedRaft {
            membership_epoch: placement_epoch,
            raft_term: 2,
            raft_log_index: placement_epoch.saturating_mul(10),
            commit_receipt_ref: reference(&format!("raft-commit-{owner}-{placement_epoch}")),
        },
    }
}

#[test]
fn generic_actor_uri_parses_arbitrary_namespaces_and_rejects_malformed_inputs() {
    let orders = ActorUri::parse("actor://orders/cart-42").expect("orders uri");
    assert_eq!(orders.namespace(), "orders");
    assert_eq!(orders.key(), "cart-42");
    assert_eq!(orders.canonical_uri(), "actor://orders/cart-42");
    assert!(orders.uri_ref().starts_with("blake3:"));

    let nested = ActorUri::parse("actor://workflows/tenant-a/run:99").expect("nested key uri");
    assert_eq!(nested.namespace(), "workflows");
    assert_eq!(nested.key(), "tenant-a/run:99");
    let projected = nested.to_actor_key(&reference("ns-workflows")).expect("actor key");
    assert!(validate_actor_key(&projected).is_empty());

    // Planted negative cases: wrong scheme, missing key, path traversal, uppercase namespace.
    assert_eq!(ActorUri::parse("http://orders/cart-42"), Err(ActorMeshIssue::MalformedActorUri));
    assert_eq!(ActorUri::parse("actor://orders"), Err(ActorMeshIssue::MalformedActorUri));
    assert_eq!(ActorUri::parse("actor://Orders/cart-42"), Err(ActorMeshIssue::MalformedNamespace));
    assert_eq!(ActorUri::parse("actor://orders/../secret"), Err(ActorMeshIssue::MalformedKey));
    assert_eq!(ActorUri::parse("actor://orders/cart//42"), Err(ActorMeshIssue::MalformedKey));
    assert_eq!(ActorUri::parse("actor://orders/cart-42?x=1"), Err(ActorMeshIssue::MalformedKey));
}

#[test]
fn placement_resolution_accepts_highest_committed_fence_and_denies_advisory_or_conflicting() {
    let uri = ActorUri::parse("actor://orders/cart-42").expect("uri");
    let p1 = committed_placement("actor://orders/cart-42", "node-b", 1, 1);
    let p2 = committed_placement("actor://orders/cart-42", "node-c", 2, 2);

    let placements = [p1.clone(), p2.clone()];
    let resolved = resolve_actor_placement(&uri, &placements).expect("resolved");
    assert_eq!(resolved.owner_node, "node-c");
    assert_eq!(resolved.fence, ActorIncarnationFence {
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
    let advisory = CommittedActorPlacement {
        schema: ACTOR_CLUSTER_PLACEMENT_SCHEMA.to_string(),
        actor_uri: uri.clone(),
        owner_node: "node-c".to_string(),
        fence: ActorIncarnationFence {
            placement_epoch: 3,
            incarnation_id: 3,
        },
        authority: ActorPlacementAuthority::AdvisoryUncommitted {
            source_node_id: "node-a".to_string(),
            observed_epoch_hint: 3,
        },
    };
    assert_eq!(validate_committed_actor_placement(&advisory), Err(ActorMeshIssue::UncommittedAdvisoryPlacement));
    assert_eq!(
        resolve_actor_placement(&uri, &[p2.clone(), advisory]),
        Err(ActorMeshIssue::UncommittedAdvisoryPlacement)
    );

    // Planted negative: conflicting committed owners at the same fence deny fail-closed.
    let conflicting = committed_placement("actor://orders/cart-42", "node-a", 2, 2);
    assert_eq!(
        resolve_actor_placement(&uri, &[p2, conflicting]),
        Err(ActorMeshIssue::ConflictingCommittedPlacement)
    );
}

#[test]
fn incarnation_fence_and_dedup_key_reject_stale_writes_and_payload_conflicts() {
    let p2 = committed_placement("actor://orders/cart-42", "node-c", 2, 3);

    assert!(
        validate_incarnation_fence(&p2, "node-c", ActorIncarnationFence {
            placement_epoch: 2,
            incarnation_id: 3,
        })
        .is_ok()
    );

    // Planted negative: stale placement epoch denied.
    assert_eq!(
        validate_incarnation_fence(&p2, "node-b", ActorIncarnationFence {
            placement_epoch: 1,
            incarnation_id: 3,
        }),
        Err(ActorMeshIssue::StalePlacementEpoch { expected: 2, actual: 1 })
    );

    // Planted negative: stale incarnation within same epoch denied.
    assert_eq!(
        validate_incarnation_fence(&p2, "node-c", ActorIncarnationFence {
            placement_epoch: 2,
            incarnation_id: 2,
        }),
        Err(ActorMeshIssue::StaleIncarnation { expected: 3, actual: 2 })
    );

    // Planted negative: wrong owner node at matching fence denied.
    assert_eq!(
        validate_incarnation_fence(&p2, "node-b", ActorIncarnationFence {
            placement_epoch: 2,
            incarnation_id: 3,
        }),
        Err(ActorMeshIssue::OwnerNodeMismatch {
            expected: "node-c".to_string(),
            actual: "node-b".to_string(),
        })
    );

    // Deterministic retry deduplication key & payload conflict detection.
    let uri = ActorUri::parse("actor://orders/cart-42").expect("uri");
    let k1 = ActorInvocationDedupKey::derive(&uri, "req-1", b"add-item:sku-7").expect("dedup key 1");
    let k1_retry = ActorInvocationDedupKey::derive(&uri, "req-1", b"add-item:sku-7").expect("dedup key retry");
    let k1_mutated = ActorInvocationDedupKey::derive(&uri, "req-1", b"add-item:sku-9").expect("dedup key mutated");
    let k2 = ActorInvocationDedupKey::derive(&uri, "req-2", b"add-item:sku-7").expect("dedup key 2");

    assert_eq!(k1, k1_retry);
    assert_eq!(
        classify_invocation_dedup(DedupComparison {
            committed: &k1,
            incoming: &k1_retry,
        }),
        ActorDedupVerdict::ExactReplay
    );
    assert_eq!(
        classify_invocation_dedup(DedupComparison {
            committed: &k1,
            incoming: &k1_mutated,
        }),
        ActorDedupVerdict::PayloadConflict
    );
    assert_eq!(
        classify_invocation_dedup(DedupComparison {
            committed: &k1,
            incoming: &k2,
        }),
        ActorDedupVerdict::Distinct
    );
}
