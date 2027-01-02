//! Planted negative verification tests for uncommitted-advisory placement denial,
//! stale-incarnation split-brain rejection, dedup payload conflicts, post-effect
//! uncertainty preservation, and corrupted snapshot wake denial.
//!
//! r[verify molten.addressable_actor.location_transparent_cluster_mesh]
//! r[verify molten.fabric_membership.live_liveness_and_epoch_placement]

use super::super::*;

#[test]
fn uncommitted_advisory_placement_dedup_conflict_and_uncertain_effect_deny_fail_closed() {
    let mut router = super::mesh::setup_orders_cluster();

    // Planted negative 1: Uncommitted advisory placement is rejected fail-closed.
    let advisory = molten_core::addressable_actor::CommittedEntityPlacement {
        schema: molten_core::addressable_actor::ACTOR_CLUSTER_PLACEMENT_SCHEMA.to_string(),
        actor_uri: molten_core::addressable_actor::EntityLocator::parse("actor://orders/advisory-cart").expect("uri"),
        owner_node: "node-b".to_string(),
        fence: molten_core::addressable_actor::EntityIncarnationFence {
            placement_epoch: 1,
            incarnation_id: 1,
        },
        authority: molten_core::addressable_actor::EntityPlacementAuthority::AdvisoryUncommitted {
            source_node_id: "node-a".to_string(),
            observed_epoch_hint: 1,
        },
    };
    assert!(matches!(
        router.admit_committed_actor_placement(advisory, Vec::new(), 0),
        Err(ClusterRouterError::UncommittedAdvisoryPlacement { .. })
    ));

    // Planted negative 2: Reusing req-1 with a different payload fails closed.
    let mut handler = super::mesh::OrderCartHandler::default();
    let mut transport = RecordingForwardTransport::new();
    router
        .invoke_actor_uri(
            &ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: "actor://orders/cart-42",
                logical_request_id: "req-1",
                payload: b"sku-book=1",
                now_tick: 1,
            },
            &mut handler,
            &mut transport,
        )
        .expect("commit req-1");
    assert!(matches!(
        router.invoke_actor_uri(
            &ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: "actor://orders/cart-42",
                logical_request_id: "req-1",
                payload: b"sku-book=999",
                now_tick: 2,
            },
            &mut handler,
            &mut transport,
        ),
        Err(ClusterRouterError::DedupPayloadConflict { .. })
    ));

    // Planted negative 3: Uncertain post-effect refuses automatic replay.
    router
        .record_uncertain_post_effect(UncertainEffectInput {
            actor_uri: "actor://orders/cart-42",
            logical_request_id: "req-ext-charge",
            effect_ref: &super::super::digest::blake3_ref(b"charge-tx-42"),
        })
        .expect("record uncertain effect");
    assert!(matches!(
        router.invoke_actor_uri(
            &ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: "actor://orders/cart-42",
                logical_request_id: "req-ext-charge",
                payload: b"charge=100",
                now_tick: 3,
            },
            &mut handler,
            &mut transport,
        ),
        Err(ClusterRouterError::UncertainPostEffectPending { .. })
    ));
}

#[test]
fn stale_incarnation_split_brain_writes_and_corrupted_snapshot_wake_deny_fail_closed() {
    let mut router = super::mesh::setup_orders_cluster();
    let mut handler = super::mesh::OrderCartHandler::default();
    let epoch_2 = super::mesh::committed_epoch(super::mesh::EpochSpec {
        membership_epoch: 2,
        placement_epoch: 2,
        fencing_token: 11,
        active_nodes: &["node-a", "node-c"],
        unavailable_nodes: &["node-b"],
    });
    let mut replay_handler = super::mesh::OrderCartHandler::default();
    router
        .failover_actor_with_raft_epoch(
            RaftFailoverRequest {
                actor_uri: "actor://orders/cart-42",
                next_epoch: epoch_2,
                target_node: Some("node-c"),
                now_tick: 4,
            },
            &mut replay_handler,
        )
        .expect("failover to node-c");

    // Planted negative 4: Split-brain former owner writing under stale fence (1, 1) is denied.
    assert!(matches!(
        router.execute_fenced_write(
            &FencedWriteAttempt {
                actor_uri: "actor://orders/cart-42",
                node_id: "node-b",
                presented_fence: molten_core::addressable_actor::EntityIncarnationFence {
                    placement_epoch: 1,
                    incarnation_id: 1,
                },
                logical_request_id: "req-split-brain",
                payload: b"rogue-write=1",
                now_tick: 5,
            },
            &mut handler,
        ),
        Err(ClusterRouterError::StaleIncarnationFence {
            expected_epoch: 2,
            expected_incarnation: 2,
            actual_epoch: 1,
            actual_incarnation: 1,
            ..
        })
    ));

    // Planted negative 5: Current owner presenting stale incarnation (2, 1) is also denied.
    assert!(matches!(
        router.execute_fenced_write(
            &FencedWriteAttempt {
                actor_uri: "actor://orders/cart-42",
                node_id: "node-c",
                presented_fence: molten_core::addressable_actor::EntityIncarnationFence {
                    placement_epoch: 2,
                    incarnation_id: 1,
                },
                logical_request_id: "req-stale-incarnation",
                payload: b"stale-incarnation=1",
                now_tick: 5,
            },
            &mut handler,
        ),
        Err(ClusterRouterError::StaleIncarnationFence {
            expected_epoch: 2,
            expected_incarnation: 2,
            actual_epoch: 2,
            actual_incarnation: 1,
            ..
        })
    ));

    // Planted negative 6: Corrupted durable snapshot denies dormant wake fail-closed.
    router.sleep_actor_dormant("actor://orders/cart-42").expect("sleep");
    router.snapshots.get_mut("actor://orders/cart-42").expect("snapshot exists").state_bytes.push(b'!');
    assert!(matches!(
        router.wake_dormant_actor("actor://orders/cart-42"),
        Err(ClusterRouterError::SnapshotIntegrityMismatch { .. })
    ));
}
