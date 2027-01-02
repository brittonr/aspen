//! Lease-fenced failover, failback, and automatic quarantine replay capsule tests.

use super::super::*;

fn verify_handover_b_to_c(router: &mut ClusterActorRouter, handler: &mut super::AccumulatorHandler) {
    // Node B crashes at tick 3. Failover before lease expiry (tick 9) is denied!
    router.set_node_state("node-b", ClusterNodeState::Crashed).unwrap();
    let mut replay_handler = super::AccumulatorHandler::default();
    let too_early = router.failover_actor(
        ActorHandoverRequest {
            actor_id: "actor-ledger",
            target_node: "node-c",
            now_tick: 9,
        },
        &mut replay_handler,
    );
    assert!(matches!(too_early, Err(ClusterRouterError::LeaseNotExpired { .. })));

    // At tick 10 lease expires; Node C replays from initial_state (42) + cmd-1 (+5 => 47) at epoch 2.
    let failover_c = router
        .failover_actor(
            ActorHandoverRequest {
                actor_id: "actor-ledger",
                target_node: "node-c",
                now_tick: 10,
            },
            &mut replay_handler,
        )
        .unwrap();
    assert_eq!(failover_c.previous_owner, "node-b");
    assert_eq!(failover_c.new_owner, "node-c");
    assert_eq!(failover_c.new_epoch, 2);
    assert_eq!(failover_c.replayed_entries, 1);

    // Node C commits cmd-2 (+7 => 54).
    let p7 = 7u64.to_le_bytes();
    let r2 = router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-ledger",
                node_id: "node-c",
                presented_epoch: 2,
                command_id: "cmd-2",
                payload: &p7,
                now_tick: 11,
            },
            handler,
        )
        .unwrap();
    assert_eq!(r2.seq, 2);

    // drain_and_failback rejects same source/target and unhealthy source.
    verify_handover_post_fencing(router, handler, &mut replay_handler);
}

fn verify_handover_post_fencing(
    router: &mut ClusterActorRouter,
    handler: &mut super::AccumulatorHandler,
    replay_handler: &mut super::AccumulatorHandler,
) {
    assert!(matches!(
        router.drain_and_failback(
            DrainFailbackRequest {
                actor_id: "actor-ledger",
                source_node: "node-c",
                target_node: "node-c",
                now_tick: 12
            },
            replay_handler,
        ),
        Err(ClusterRouterError::SameSourceAndTargetNode(_))
    ));

    // Node B recovers and tries stale epoch 1 -> rejected with StalePlacementEpoch!
    router.set_node_state("node-b", ClusterNodeState::Healthy).unwrap();
    let p1 = 1u64.to_le_bytes();
    let stale = router.execute_on_node(
        &ActorInvocationRequest {
            actor_id: "actor-ledger",
            node_id: "node-b",
            presented_epoch: 1,
            command_id: "cmd-stale",
            payload: &p1,
            now_tick: 12,
        },
        handler,
    );
    assert!(matches!(
        stale,
        Err(ClusterRouterError::StalePlacementEpoch {
            presented_epoch: 1,
            current_epoch: 2,
            ..
        })
    ));
}

fn verify_failback_c_to_b(router: &mut ClusterActorRouter, handler: &mut super::AccumulatorHandler) {
    // Unhealthy source node in drain_and_failback is rejected fail-closed.
    let mut replay_handler = super::AccumulatorHandler::default();
    router.set_node_state("node-c", ClusterNodeState::Partitioned).unwrap();
    assert!(matches!(
        router.drain_and_failback(
            DrainFailbackRequest {
                actor_id: "actor-ledger",
                source_node: "node-c",
                target_node: "node-b",
                now_tick: 13
            },
            &mut replay_handler,
        ),
        Err(ClusterRouterError::NodeUnavailable { .. })
    ));
    router.set_node_state("node-c", ClusterNodeState::Healthy).unwrap();

    // Graceful drain & failback C -> B at tick 13 (epoch 3), replaying from initial_state (42).
    let mut failback_replay = super::AccumulatorHandler::default();
    let failback_b = router
        .drain_and_failback(
            DrainFailbackRequest {
                actor_id: "actor-ledger",
                source_node: "node-c",
                target_node: "node-b",
                now_tick: 13,
            },
            &mut failback_replay,
        )
        .unwrap();
    assert_eq!(failback_b.new_owner, "node-b");
    assert_eq!(failback_b.new_epoch, 3);
    assert_eq!(failback_b.replayed_entries, 2);

    verify_post_failback_step(router, handler);
}

fn verify_post_failback_step(router: &mut ClusterActorRouter, handler: &mut super::AccumulatorHandler) {
    // Node C stale epoch 2 is now fenced out too!
    let p3 = 3u64.to_le_bytes();
    let stale_c = router.execute_on_node(
        &ActorInvocationRequest {
            actor_id: "actor-ledger",
            node_id: "node-c",
            presented_epoch: 2,
            command_id: "cmd-3",
            payload: &p3,
            now_tick: 14,
        },
        handler,
    );
    assert!(matches!(
        stale_c,
        Err(ClusterRouterError::StalePlacementEpoch {
            presented_epoch: 2,
            current_epoch: 3,
            ..
        })
    ));

    // Retrying cmd-2 on Node B after failback is deduplicated; cmd-3 (+8 => 62) commits cleanly!
    let p7 = 7u64.to_le_bytes();
    let r2_dup = router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-ledger",
                node_id: "node-b",
                presented_epoch: 3,
                command_id: "cmd-2",
                payload: &p7,
                now_tick: 14,
            },
            handler,
        )
        .unwrap();
    assert!(r2_dup.deduplicated);
    let p8 = 8u64.to_le_bytes();
    let r3 = router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-ledger",
                node_id: "node-b",
                presented_epoch: 3,
                command_id: "cmd-3",
                payload: &p8,
                now_tick: 15,
            },
            handler,
        )
        .unwrap();
    assert_eq!(r3.seq, 3);
    assert_eq!(handler.side_effects, vec!["cmd-1", "cmd-2", "cmd-3"]);
    let snap = router.snapshot("actor-ledger").unwrap();
    assert_eq!(snap.state_bytes, 62u64.to_le_bytes());
}

#[test]
fn lease_fenced_b_to_c_to_b_handover_preserves_nonzero_initial_state_and_has_zero_duplicates() {
    let mut router = ClusterActorRouter::new(10).unwrap();
    router.register_node("node-a");
    router.register_node("node-b");
    router.register_node("node-c");

    // Place actor with non-zero initial state (42) to prove failover replay preserves initial_state!
    let lease_b1 = router.place_actor("actor-ledger", "node-b", 42u64.to_le_bytes().to_vec(), 0).unwrap();
    assert_eq!(lease_b1.placement_epoch, 1);

    let mut handler = super::AccumulatorHandler::default();
    let p5 = 5u64.to_le_bytes();
    let r1 = router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-ledger",
                node_id: "node-b",
                presented_epoch: 1,
                command_id: "cmd-1",
                payload: &p5,
                now_tick: 1,
            },
            &mut handler,
        )
        .unwrap();
    assert_eq!(r1.seq, 1);
    assert!(!r1.deduplicated);

    // Retrying cmd-1 on Node B is deduplicated with zero duplicate side effects.
    let r1_dup = router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-ledger",
                node_id: "node-b",
                presented_epoch: 1,
                command_id: "cmd-1",
                payload: &p5,
                now_tick: 2,
            },
            &mut handler,
        )
        .unwrap();
    assert!(r1_dup.deduplicated);
    assert_eq!(handler.side_effects, vec!["cmd-1"]);

    verify_handover_b_to_c(&mut router, &mut handler);
    verify_failback_c_to_b(&mut router, &mut handler);
}
