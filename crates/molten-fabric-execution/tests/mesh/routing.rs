pub(crate) fn run_forward_failover_and_dedup() -> super::TestResult<()> {
    let uri = "actor://orders/cart-c3";
    let mut harness = super::ActorHarness::new(uri)?;
    let r2_after_state_ref = verify_forward_and_dormant_wake(&mut harness, uri)?;
    let is_dedup_ok = verify_failover_and_retry_dedup(&mut harness, ExpectedActorState {
        uri,
        expected_state_ref: &r2_after_state_ref,
    })?;
    let (is_stale_fence_denied, is_conflict_denied) = verify_stale_fence_and_conflict(&mut harness, uri);

    let _ = super::emit_receipt(&super::ReceiptSpec {
        scenario: "actor_cluster_routing_failover_and_stale_incarnation",
        initial_state: "owner=node-b,epoch=1,inc=1",
        planted_fault: "owner_crash + stale_incarnation_fence + dedup_payload_conflict",
        observed_outcome: "rerouted=node-c,epoch=2,inc=3,dedup_exact=true,stale_denied=true,conflict_denied=true",
        pass_predicate: "rerouted_to_c && exact_once_dedup && stale_fence_denied && conflict_denied",
        is_passed: is_dedup_ok && is_stale_fence_denied && is_conflict_denied,
    })?;
    Ok(())
}

fn verify_forward_and_dormant_wake(harness: &mut super::ActorHarness, uri: &str) -> super::TestResult<String> {
    let r1 = harness
        .invoke(&molten_fabric_execution::cluster_router::ClusterInvocationRequest {
            caller_node: "node-a",
            actor_uri: uri,
            logical_request_id: "req-1",
            payload: b"sku-gpu=1",
            now_tick: 1,
        })
        .map_err(|e| e.to_string())?;
    assert!(r1.forwarded);
    assert_eq!(r1.owner_node, "node-b");
    assert_eq!(r1.outcome, molten_core::addressable_actor::EntityInvocationOutcomeClass::Committed);

    let _cp = harness.router.sleep_actor_dormant(uri).map_err(|e| e.to_string())?;
    assert!(harness.router.is_actor_dormant(uri));
    let r2 = harness
        .invoke(&molten_fabric_execution::cluster_router::ClusterInvocationRequest {
            caller_node: "node-a",
            actor_uri: uri,
            logical_request_id: "req-2",
            payload: b"sku-nvme=2",
            now_tick: 2,
        })
        .map_err(|e| e.to_string())?;
    assert!(r2.woke_from_snapshot);
    assert_eq!(r2.incarnation_id, 2);
    Ok(r2.after_state_ref)
}

struct ExpectedActorState<'a> {
    uri: &'a str,
    expected_state_ref: &'a str,
}

fn verify_failover_and_retry_dedup(
    harness: &mut super::ActorHarness,
    expected: ExpectedActorState<'_>,
) -> super::TestResult<bool> {
    let ExpectedActorState {
        uri,
        expected_state_ref,
    } = expected;
    harness
        .router
        .set_node_state("node-b", molten_fabric_execution::cluster_router::ClusterNodeState::Crashed)
        .map_err(|e| e.to_string())?;
    let mut replay_h = super::BoundedOrdersHandler::default();
    let failover = harness
        .router
        .failover_actor_with_raft_epoch(
            molten_fabric_execution::cluster_router::RaftFailoverRequest {
                actor_uri: uri,
                next_epoch: super::committed_epoch(super::EpochSpec {
                    membership_epoch: 2,
                    placement_epoch: 2,
                    fencing_token: 11,
                    active_nodes: &["node-a", "node-c"],
                    unavailable_nodes: &["node-b"],
                }),
                target_node: Some("node-c"),
                now_tick: 5,
            },
            &mut replay_h,
        )
        .map_err(|e| e.to_string())?;
    assert_eq!(failover.previous_owner, "node-b");
    assert_eq!(failover.new_owner, "node-c");
    assert_eq!(failover.new_fence, molten_core::addressable_actor::EntityIncarnationFence {
        placement_epoch: 2,
        incarnation_id: 3,
    });

    let r2_dup = harness
        .invoke(&molten_fabric_execution::cluster_router::ClusterInvocationRequest {
            caller_node: "node-a",
            actor_uri: uri,
            logical_request_id: "req-2",
            payload: b"sku-nvme=2",
            now_tick: 6,
        })
        .map_err(|e| e.to_string())?;
    assert!(r2_dup.deduplicated);
    assert_eq!(r2_dup.owner_node, "node-c");
    assert_eq!(r2_dup.outcome, molten_core::addressable_actor::EntityInvocationOutcomeClass::DeduplicatedReplay);
    assert_eq!(r2_dup.after_state_ref, expected_state_ref);
    assert_eq!(harness.handler.applied, vec!["req-1", "req-2"]);
    Ok(r2_dup.deduplicated)
}

fn verify_stale_fence_and_conflict(harness: &mut super::ActorHarness, uri: &str) -> (bool, bool) {
    let stale_fence_err = harness.router.execute_fenced_write(
        &molten_fabric_execution::cluster_router::FencedWriteAttempt {
            actor_uri: uri,
            node_id: "node-c",
            presented_fence: molten_core::addressable_actor::EntityIncarnationFence {
                placement_epoch: 1,
                incarnation_id: 2,
            },
            logical_request_id: "req-stale",
            payload: b"sku-stale=1",
            now_tick: 7,
        },
        &mut harness.handler,
    );
    let is_stale_fence_denied = matches!(
        stale_fence_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::StaleIncarnationFence {
            expected_epoch: 2,
            expected_incarnation: 3,
            actual_epoch: 1,
            actual_incarnation: 2,
            ..
        })
    );
    assert!(is_stale_fence_denied, "expected StaleIncarnationFence, got {stale_fence_err:?}");

    let conflict_err = harness.invoke(&molten_fabric_execution::cluster_router::ClusterInvocationRequest {
        caller_node: "node-a",
        actor_uri: uri,
        logical_request_id: "req-2",
        payload: b"sku-different=99",
        now_tick: 8,
    });
    let is_conflict_denied = matches!(
        conflict_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::DedupPayloadConflict { .. })
    );
    assert!(is_conflict_denied, "expected DedupPayloadConflict, got {conflict_err:?}");
    (is_stale_fence_denied, is_conflict_denied)
}
