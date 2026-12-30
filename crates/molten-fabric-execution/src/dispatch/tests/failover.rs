//! Lease-fenced failover, failback, and automatic quarantine replay capsule tests.

use super::super::*;

fn verify_handover_b_to_c(router: &mut ClusterActorRouter, handler: &mut super::AccumulatorHandler) {
    // Node B crashes at tick 3. Failover before lease expiry (tick 9) is denied!
    router.set_node_state("node-b", ClusterNodeState::Crashed).unwrap();
    let mut replay_handler = super::AccumulatorHandler::default();
    let too_early = router.failover_actor("actor-ledger", "node-c", 9, &mut replay_handler);
    assert!(matches!(too_early, Err(ClusterRouterError::LeaseNotExpired { .. })));

    // At tick 10 lease expires; Node C replays from initial_state (42) + cmd-1 (+5 => 47) at epoch 2.
    let failover_c = router.failover_actor("actor-ledger", "node-c", 10, &mut replay_handler).unwrap();
    assert_eq!(failover_c.previous_owner, "node-b");
    assert_eq!(failover_c.new_owner, "node-c");
    assert_eq!(failover_c.new_epoch, 2);
    assert_eq!(failover_c.replayed_entries, 1);

    // Node C commits cmd-2 (+7 => 54).
    let p7 = 7u64.to_le_bytes();
    let r2 = router
        .execute_on_node(&super::exec_req("actor-ledger", "node-c", 2, "cmd-2", &p7, 11), handler)
        .unwrap();
    assert_eq!(r2.seq, 2);

    // drain_and_failback rejects same source/target and unhealthy source.
    assert!(matches!(
        router.drain_and_failback("actor-ledger", "node-c", "node-c", 12, &mut replay_handler),
        Err(ClusterRouterError::SameSourceAndTargetNode(_))
    ));

    // Node B recovers and tries stale epoch 1 -> rejected with StalePlacementEpoch!
    router.set_node_state("node-b", ClusterNodeState::Healthy).unwrap();
    let p1 = 1u64.to_le_bytes();
    let stale = router.execute_on_node(&super::exec_req("actor-ledger", "node-b", 1, "cmd-stale", &p1, 12), handler);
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
        router.drain_and_failback("actor-ledger", "node-c", "node-b", 13, &mut replay_handler),
        Err(ClusterRouterError::NodeUnavailable { .. })
    ));
    router.set_node_state("node-c", ClusterNodeState::Healthy).unwrap();

    // Graceful drain & failback C -> B at tick 13 (epoch 3), replaying from initial_state (42).
    let mut failback_replay = super::AccumulatorHandler::default();
    let failback_b = router.drain_and_failback("actor-ledger", "node-c", "node-b", 13, &mut failback_replay).unwrap();
    assert_eq!(failback_b.new_owner, "node-b");
    assert_eq!(failback_b.new_epoch, 3);
    assert_eq!(failback_b.replayed_entries, 2);

    // Node C stale epoch 2 is now fenced out too!
    let p3 = 3u64.to_le_bytes();
    let stale_c = router.execute_on_node(&super::exec_req("actor-ledger", "node-c", 2, "cmd-3", &p3, 14), handler);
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
        .execute_on_node(&super::exec_req("actor-ledger", "node-b", 3, "cmd-2", &p7, 14), handler)
        .unwrap();
    assert!(r2_dup.deduplicated);
    let p8 = 8u64.to_le_bytes();
    let r3 = router
        .execute_on_node(&super::exec_req("actor-ledger", "node-b", 3, "cmd-3", &p8, 15), handler)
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
        .execute_on_node(&super::exec_req("actor-ledger", "node-b", 1, "cmd-1", &p5, 1), &mut handler)
        .unwrap();
    assert_eq!(r1.seq, 1);
    assert!(!r1.deduplicated);

    // Retrying cmd-1 on Node B is deduplicated with zero duplicate side effects.
    let r1_dup = router
        .execute_on_node(&super::exec_req("actor-ledger", "node-b", 1, "cmd-1", &p5, 2), &mut handler)
        .unwrap();
    assert!(r1_dup.deduplicated);
    assert_eq!(handler.side_effects, vec!["cmd-1"]);

    verify_handover_b_to_c(&mut router, &mut handler);
    verify_failback_c_to_b(&mut router, &mut handler);
}

#[test]
fn trap_budget_exceeded_and_replay_divergence_emit_quarantine_replay_capsules_with_real_refs() {
    let mut router = ClusterActorRouter::new(10).unwrap();
    router.register_node("node-b");
    router.register_node("node-c");
    let p1 = 1u64.to_le_bytes();
    let p4 = 4u64.to_le_bytes();

    // 1. Actor trap -> automatic quarantine capsule with real execution-derived BLAKE3 refs.
    router.place_actor("actor-trap", "node-b", 0u64.to_le_bytes().to_vec(), 0).unwrap();
    let mut trap_h = super::AccumulatorHandler {
        inject_trap_on: Some("bad-cmd".into()),
        ..Default::default()
    };
    let err = router
        .execute_on_node(&super::exec_req("actor-trap", "node-b", 1, "bad-cmd", &p1, 1), &mut trap_h)
        .unwrap_err();
    let ClusterRouterError::Quarantined(capsule) = err else {
        panic!("expected quarantine capsule, got {err:?}");
    };
    assert_eq!(capsule.schema, QUARANTINE_CAPSULE_SCHEMA_V1);
    assert_eq!(capsule.reason.kind_str(), "actor-trap");
    assert!(capsule.capsule_ref.starts_with("blake3:"));
    assert_ne!(capsule.effect_request_ref, super::super::digest::blake3_ref(b"quarantine:effect-request"));
    assert_ne!(capsule.effect_response_ref, super::super::digest::blake3_ref(b"quarantine:effect-response"));
    assert_ne!(capsule.action_ref, super::super::digest::blake3_ref(b"quarantine:action"));
    assert_ne!(capsule.receipt_ref, super::super::digest::blake3_ref(b"quarantine:receipt"));
    // Subsequent execution on quarantined actor is blocked fail-closed.
    let blocked = router.execute_on_node(&super::exec_req("actor-trap", "node-b", 1, "ok-cmd", &p1, 2), &mut trap_h);
    assert!(matches!(blocked, Err(ClusterRouterError::ActorQuarantined { .. })));

    // 2. Budget exceeded -> automatic quarantine capsule.
    router.place_actor("actor-budget", "node-b", 0u64.to_le_bytes().to_vec(), 0).unwrap();
    let mut budget_h = super::AccumulatorHandler {
        inject_budget_on: Some("heavy-cmd".into()),
        ..Default::default()
    };
    let err = router
        .execute_on_node(&super::exec_req("actor-budget", "node-b", 1, "heavy-cmd", &p1, 1), &mut budget_h)
        .unwrap_err();
    assert!(matches!(
        err,
        ClusterRouterError::Quarantined(c) if c.reason.kind_str() == "budget-exceeded"
    ));

    // 3. Replay divergence on failover -> automatic quarantine capsule carries actual step refs!
    router.place_actor("actor-div", "node-b", 10u64.to_le_bytes().to_vec(), 0).unwrap();
    let mut good_h = super::AccumulatorHandler::default();
    router
        .execute_on_node(&super::exec_req("actor-div", "node-b", 1, "cmd-1", &p4, 1), &mut good_h)
        .unwrap();
    router.set_node_state("node-b", ClusterNodeState::Crashed).unwrap();
    let mut buggy_replay = super::AccumulatorHandler {
        corrupt_replay_on: Some("cmd-1".into()),
        ..Default::default()
    };
    let div_err = router.failover_actor("actor-div", "node-c", 10, &mut buggy_replay).unwrap_err();
    let ClusterRouterError::Quarantined(div_cap) = div_err else {
        panic!("expected divergence quarantine capsule, got {div_err:?}");
    };
    assert_eq!(div_cap.reason.kind_str(), "replay-divergence");
    assert_ne!(div_cap.expected_state_ref, div_cap.actual_state_ref);
    assert_eq!(div_cap.effect_request_ref, super::super::digest::blake3_ref(b"cmd-1"));
    assert_eq!(div_cap.input_ref, super::super::digest::blake3_ref(&p4));
}
