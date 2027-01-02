pub(crate) fn run_poison_oversized_advisory_and_divergence_cases() -> super::TestResult<()> {
    let uri_poison = "actor://orders/poison-case";
    let mut harness = super::ActorHarness::new(uri_poison)?;
    let (is_long_ns_denied, is_long_key_denied, is_req_bound_denied) =
        verify_uri_and_request_bounds(&mut harness, uri_poison);
    let (is_advisory_denied, is_over_quarantined) = verify_advisory_and_oversized(&mut harness)?;
    let (is_poison_quarantined, is_blocked_after) = verify_poison_quarantine(&mut harness, uri_poison);
    let is_div_quarantined = verify_replay_divergence_quarantine(&mut harness)?;
    assert!(is_long_ns_denied);
    assert!(is_div_quarantined);

    let _ = super::emit_receipt(&super::ReceiptSpec {
        scenario: "actor_poison_oversized_advisory_and_divergence_denials",
        initial_state: "max_envelope_bytes=4096",
        planted_fault: "oversized_uri + oversized_req_id + advisory_placement + oversized_payload + poison_message + replay_divergence",
        observed_outcome: "all_6_planted_negatives_denied_fail_closed_with_quarantine_capsules",
        pass_predicate: "long_ns_denied && long_key_denied && req_bound_denied && advisory_denied && over_quarantined && poison_quarantined && blocked_after && div_quarantined",
        is_passed: is_long_ns_denied
            && is_long_key_denied
            && is_req_bound_denied
            && is_advisory_denied
            && is_over_quarantined
            && is_poison_quarantined
            && is_blocked_after
            && is_div_quarantined,
    })?;
    Ok(())
}

fn verify_uri_and_request_bounds(harness: &mut super::ActorHarness, uri_poison: &str) -> (bool, bool, bool) {
    let long_ns = format!("actor://{}/k", "a".repeat(molten_core::addressable_actor::MAX_ACTOR_NAMESPACE_BYTES + 1));
    let is_long_ns_denied = matches!(
        molten_core::addressable_actor::EntityLocator::parse(&long_ns),
        Err(molten_core::addressable_actor::EntityFabricnetIssue::MalformedNamespace)
    );
    assert!(is_long_ns_denied, "oversized namespace must deny with MalformedNamespace");

    let long_key =
        format!("actor://orders/{}", "k".repeat(molten_core::addressable_actor::MAX_ACTOR_URI_KEY_BYTES + 1));
    let is_long_key_denied = matches!(
        molten_core::addressable_actor::EntityLocator::parse(&long_key),
        Err(molten_core::addressable_actor::EntityFabricnetIssue::MalformedKey)
    );
    assert!(is_long_key_denied, "oversized key must deny with MalformedKey");

    let long_req_id = "r".repeat(molten_core::addressable_actor::MAX_ACTOR_LOGICAL_REQUEST_ID_BYTES + 1);
    let req_bound_err = harness.invoke(&molten_fabric_execution::cluster_router::ClusterInvocationRequest {
        caller_node: "node-a",
        actor_uri: uri_poison,
        logical_request_id: &long_req_id,
        payload: b"ok",
        now_tick: 1,
    });
    let is_req_bound_denied = matches!(
        req_bound_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::InvalidActorUri { ref reason, .. })
            if reason == molten_core::addressable_actor::EntityFabricnetIssue::MalformedLogicalRequestId.code()
    );
    assert!(is_req_bound_denied, "expected MalformedLogicalRequestId denial, got {req_bound_err:?}");
    (is_long_ns_denied, is_long_key_denied, is_req_bound_denied)
}

fn verify_advisory_and_oversized(harness: &mut super::ActorHarness) -> super::TestResult<(bool, bool)> {
    let advisory_placement = molten_core::addressable_actor::CommittedEntityPlacement {
        schema: molten_core::addressable_actor::ACTOR_CLUSTER_PLACEMENT_SCHEMA.to_owned(),
        actor_uri: molten_core::addressable_actor::EntityLocator::parse("actor://orders/advisory-only")
            .map_err(|e| format!("{e:?}"))?,
        owner_node: "node-b".to_owned(),
        fence: molten_core::addressable_actor::EntityIncarnationFence {
            placement_epoch: 1,
            incarnation_id: 1,
        },
        authority: molten_core::addressable_actor::EntityPlacementAuthority::AdvisoryUncommitted {
            source_node_id: "node-a".to_owned(),
            observed_epoch_hint: 1,
        },
    };
    let advisory_err = harness.router.admit_committed_actor_placement(advisory_placement, Vec::new(), 1);
    let is_advisory_denied = matches!(
        advisory_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::UncommittedAdvisoryPlacement { .. })
    );
    assert!(is_advisory_denied, "expected UncommittedAdvisoryPlacement, got {advisory_err:?}");

    let uri_over = "actor://orders/oversized-env";
    harness
        .router
        .admit_committed_actor_placement(
            super::committed_placement(super::PlacementSpec {
                uri: uri_over,
                owner: "node-b",
                epoch: 1,
                inc: 1,
            })?,
            b"init".to_vec(),
            0,
        )
        .map_err(|e| e.to_string())?;
    let oversized_payload = vec![b'X'; super::MAX_ACTOR_ENVELOPE_BYTES + 1];
    let over_err = harness.invoke(&molten_fabric_execution::cluster_router::ClusterInvocationRequest {
        caller_node: "node-a",
        actor_uri: uri_over,
        logical_request_id: "req-oversized",
        payload: &oversized_payload,
        now_tick: 2,
    });
    let is_over_quarantined = matches!(
        over_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::Quarantined(ref cap))
            if cap.schema == molten_fabric_execution::cluster_router::QUARANTINE_CAPSULE_SCHEMA_V1
                && cap.reason.kind_str() == "budget-exceeded"
    );
    assert!(is_over_quarantined, "oversized envelope must emit budget-exceeded quarantine capsule");
    Ok((is_advisory_denied, is_over_quarantined))
}

fn verify_poison_quarantine(harness: &mut super::ActorHarness, uri_poison: &str) -> (bool, bool) {
    let poison_err = harness.invoke(&molten_fabric_execution::cluster_router::ClusterInvocationRequest {
        caller_node: "node-a",
        actor_uri: uri_poison,
        logical_request_id: "req-poison",
        payload: b"POISON:corrupt-order",
        now_tick: 3,
    });
    let is_poison_quarantined = matches!(
        poison_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::Quarantined(ref cap))
            if cap.schema == molten_fabric_execution::cluster_router::QUARANTINE_CAPSULE_SCHEMA_V1
                && cap.reason.kind_str() == "actor-trap"
                && cap.capsule_ref.starts_with("blake3:")
    );
    assert!(is_poison_quarantined, "poison message must emit actor-trap quarantine capsule");

    let blocked_after = harness.invoke(&molten_fabric_execution::cluster_router::ClusterInvocationRequest {
        caller_node: "node-a",
        actor_uri: uri_poison,
        logical_request_id: "req-after-poison",
        payload: b"healthy=1",
        now_tick: 4,
    });
    let is_blocked_after = matches!(
        blocked_after,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::ActorQuarantined { .. })
    );
    assert!(is_blocked_after, "expected ActorQuarantined after poison trap, got {blocked_after:?}");
    (is_poison_quarantined, is_blocked_after)
}

fn verify_replay_divergence_quarantine(harness: &mut super::ActorHarness) -> super::TestResult<bool> {
    let uri_div = "actor://orders/divergence";
    harness
        .router
        .admit_committed_actor_placement(
            super::committed_placement(super::PlacementSpec {
                uri: uri_div,
                owner: "node-b",
                epoch: 1,
                inc: 1,
            })?,
            b"init".to_vec(),
            0,
        )
        .map_err(|e| e.to_string())?;
    let _ = harness
        .invoke(&molten_fabric_execution::cluster_router::ClusterInvocationRequest {
            caller_node: "node-a",
            actor_uri: uri_div,
            logical_request_id: "cmd-div",
            payload: b"good=1",
            now_tick: 5,
        })
        .map_err(|e| e.to_string())?;
    harness
        .router
        .set_node_state("node-b", molten_fabric_execution::cluster_router::ClusterNodeState::Crashed)
        .map_err(|e| e.to_string())?;
    let mut bad_replay = super::BoundedOrdersHandler {
        applied: Vec::new(),
        corrupt_replay_on: Some("cmd-div".to_owned()),
    };
    let div_err = harness.router.failover_actor_with_raft_epoch(
        molten_fabric_execution::cluster_router::RaftFailoverRequest {
            actor_uri: uri_div,
            next_epoch: super::committed_epoch(super::EpochSpec {
                membership_epoch: 2,
                placement_epoch: 2,
                fencing_token: 12,
                active_nodes: &["node-a", "node-c"],
                unavailable_nodes: &["node-b"],
            }),
            target_node: Some("node-c"),
            now_tick: 6,
        },
        &mut bad_replay,
    );
    let is_div_quarantined = matches!(
        div_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::Quarantined(ref cap))
            if cap.reason.kind_str() == "replay-divergence" && cap.expected_state_ref != cap.actual_state_ref
    );
    assert!(is_div_quarantined, "replay divergence must emit quarantine capsule");
    assert!(harness.router.quarantines().contains_key(uri_div));
    Ok(is_div_quarantined)
}
