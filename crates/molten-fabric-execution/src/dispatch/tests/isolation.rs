//! Automatic quarantine replay capsule tests.

use super::super::*;

#[test]
fn trap_budget_exceeded_and_replay_divergence_emit_quarantine_replay_capsules_with_real_refs() {
    let mut router = ClusterActorRouter::new(10).unwrap();
    router.register_node("node-b");
    router.register_node("node-c");
    let p1 = 1u64.to_le_bytes();
    let p4 = 4u64.to_le_bytes();

    router.place_actor("actor-trap", "node-b", 0u64.to_le_bytes().to_vec(), 0).unwrap();
    let mut trap_h = super::AccumulatorHandler {
        inject_trap_on: Some("bad-cmd".into()),
        ..Default::default()
    };
    let err = router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-trap",
                node_id: "node-b",
                presented_epoch: 1,
                command_id: "bad-cmd",
                payload: &p1,
                now_tick: 1,
            },
            &mut trap_h,
        )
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
    let blocked = router.execute_on_node(
        &ActorInvocationRequest {
            actor_id: "actor-trap",
            node_id: "node-b",
            presented_epoch: 1,
            command_id: "ok-cmd",
            payload: &p1,
            now_tick: 2,
        },
        &mut trap_h,
    );
    assert!(matches!(blocked, Err(ClusterRouterError::ActorQuarantined { .. })));

    router.place_actor("actor-budget", "node-b", 0u64.to_le_bytes().to_vec(), 0).unwrap();
    let mut budget_h = super::AccumulatorHandler {
        inject_budget_on: Some("heavy-cmd".into()),
        ..Default::default()
    };
    let err = router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-budget",
                node_id: "node-b",
                presented_epoch: 1,
                command_id: "heavy-cmd",
                payload: &p1,
                now_tick: 1,
            },
            &mut budget_h,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        ClusterRouterError::Quarantined(c) if c.reason.kind_str() == "budget-exceeded"
    ));

    router.place_actor("actor-div", "node-b", 10u64.to_le_bytes().to_vec(), 0).unwrap();
    let mut good_h = super::AccumulatorHandler::default();
    router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-div",
                node_id: "node-b",
                presented_epoch: 1,
                command_id: "cmd-1",
                payload: &p4,
                now_tick: 1,
            },
            &mut good_h,
        )
        .unwrap();
    router.set_node_state("node-b", ClusterNodeState::Crashed).unwrap();
    let mut buggy_replay = super::AccumulatorHandler {
        corrupt_replay_on: Some("cmd-1".into()),
        ..Default::default()
    };
    let div_err = router
        .failover_actor(
            ActorHandoverRequest {
                actor_id: "actor-div",
                target_node: "node-c",
                now_tick: 10,
            },
            &mut buggy_replay,
        )
        .unwrap_err();
    let ClusterRouterError::Quarantined(div_cap) = div_err else {
        panic!("expected divergence quarantine capsule, got {div_err:?}");
    };
    assert_eq!(div_cap.reason.kind_str(), "replay-divergence");
    assert_ne!(div_cap.expected_state_ref, div_cap.actual_state_ref);
    assert_eq!(div_cap.effect_request_ref, super::super::digest::blake3_ref(b"cmd-1"));
    assert_eq!(div_cap.input_ref, super::super::digest::blake3_ref(&p4));
}
