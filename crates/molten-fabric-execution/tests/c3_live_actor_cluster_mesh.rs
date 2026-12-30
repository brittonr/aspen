//! C3 (`unify-live-fabric-control-and-data-plane`) Phase 5 positive and planted-negative
//! integration tests for `ClusterActorRouter` location-transparent `actor://<namespace>/<key>`
//! routing, dormant wake, Raft failover rerouting, retry deduplication, stale-incarnation
//! rejection, poison-message quarantine, and oversized-envelope denial with canonical Preserves
//! receipts.

// r[verify molten.addressable_actor.location_transparent_cluster_mesh]
// r[verify molten.fabric_membership.live_liveness_and_epoch_placement]

#![forbid(unsafe_code)]

use molten_fabric_execution::cluster_router::ClusterActorHandler;

type TestResult<T> = core::result::Result<T, String>;

const MAX_ACTOR_ENVELOPE_BYTES: usize = 4_096;

fn b3(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

struct ReceiptSpec<'a> {
    scenario: &'a str,
    initial_state: &'a str,
    planted_fault: &'a str,
    observed_outcome: &'a str,
    pass_predicate: &'a str,
    is_passed: bool,
}

fn emit_receipt(spec: &ReceiptSpec<'_>) -> TestResult<String> {
    if !spec.is_passed {
        return Err(format!("actor receipt failed predicate for {}", spec.scenario));
    }
    let val = molten_preserves_shell::record("molten-c3-actor-cluster-receipt-v1", vec![
        molten_preserves_shell::string(spec.scenario),
        molten_preserves_shell::string(spec.initial_state),
        molten_preserves_shell::string(spec.planted_fault),
        molten_preserves_shell::string(spec.observed_outcome),
        molten_preserves_shell::string(spec.pass_predicate),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&val).map_err(|e| e.to_string())?;
    if !receipt_ref.starts_with("blake3:") || receipt_ref.len() != 71 {
        return Err(format!("invalid canonical receipt ref: {receipt_ref}"));
    }
    println!("c3_actor_receipt scenario={} ref={receipt_ref} outcome={}", spec.scenario, spec.observed_outcome);
    Ok(receipt_ref)
}

#[derive(Default)]
struct BoundedOrdersHandler {
    applied: Vec<String>,
    corrupt_replay_on: Option<String>,
}

impl ClusterActorHandler for BoundedOrdersHandler {
    fn apply(
        &mut self,
        state: &[u8],
        command_id: &str,
        payload: &[u8],
    ) -> Result<
        molten_fabric_execution::cluster_router::ActorStepResult,
        molten_fabric_execution::cluster_router::QuarantineReason,
    > {
        if payload.len() > MAX_ACTOR_ENVELOPE_BYTES {
            return Err(molten_fabric_execution::cluster_router::QuarantineReason::BudgetExceeded {
                budget_kind: "envelope-bytes".to_owned(),
                limit: MAX_ACTOR_ENVELOPE_BYTES as u64,
                observed: payload.len() as u64,
            });
        }
        let text = String::from_utf8(payload.to_vec()).map_err(|_| {
            molten_fabric_execution::cluster_router::QuarantineReason::ActorTrap {
                detail: "poison-non-utf8-envelope".to_owned(),
            }
        })?;
        if text.starts_with("POISON:") {
            return Err(molten_fabric_execution::cluster_router::QuarantineReason::ActorTrap {
                detail: format!("poison-command:{text}"),
            });
        }
        let mut lines: Vec<String> = String::from_utf8(state.to_vec())
            .map_err(|_| molten_fabric_execution::cluster_router::QuarantineReason::ActorTrap {
                detail: "corrupt-actor-state".to_owned(),
            })?
            .lines()
            .filter(|l| !l.is_empty())
            .map(ToString::to_string)
            .collect();
        if self.corrupt_replay_on.as_deref() == Some(command_id) {
            lines.push("DIVERGED".to_owned());
        } else {
            lines.push(text);
        }
        self.applied.push(command_id.to_owned());
        let new_state = lines.join("\n").into_bytes();
        let output_ref = format!("blake3:{}", blake3::hash(&new_state).to_hex());
        Ok(molten_fabric_execution::cluster_router::ActorStepResult {
            effect_request_ref: format!("blake3:{}", blake3::hash(command_id.as_bytes()).to_hex()),
            effect_response_ref: output_ref.clone(),
            output_ref,
            new_state,
        })
    }
}

fn committed_epoch(
    membership_epoch: u64,
    placement_epoch: u64,
    fencing_token: u64,
    active_nodes: &[&str],
    unavailable_nodes: &[&str],
) -> molten_core::fabric_membership::CommittedEpochToken {
    molten_core::fabric_membership::CommittedEpochToken {
        schema: molten_core::fabric_membership::COMMITTED_EPOCH_TOKEN_SCHEMA.to_owned(),
        membership_epoch,
        placement_epoch,
        raft_term: 5,
        raft_log_index: placement_epoch.saturating_mul(100),
        fencing_token,
        commit_receipt_ref: b3(&format!("epoch-{membership_epoch}-{placement_epoch}")),
        active_nodes: active_nodes.iter().map(|s| (*s).to_owned()).collect(),
        unavailable_nodes: unavailable_nodes.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn committed_placement(
    uri: &str,
    owner: &str,
    epoch: u64,
    inc: u64,
) -> TestResult<molten_core::addressable_actor::CommittedActorPlacement> {
    Ok(molten_core::addressable_actor::CommittedActorPlacement {
        schema: molten_core::addressable_actor::ACTOR_CLUSTER_PLACEMENT_SCHEMA.to_owned(),
        actor_uri: molten_core::addressable_actor::ActorUri::parse(uri).map_err(|e| format!("{e:?}"))?,
        owner_node: owner.to_owned(),
        fence: molten_core::addressable_actor::ActorIncarnationFence {
            placement_epoch: epoch,
            incarnation_id: inc,
        },
        authority: molten_core::addressable_actor::ActorPlacementAuthority::CommittedRaft {
            membership_epoch: epoch,
            raft_term: 5,
            raft_log_index: epoch.saturating_mul(100),
            commit_receipt_ref: b3(&format!("place-{uri}-{owner}-{epoch}")),
        },
    })
}

fn setup_router(uri: &str) -> TestResult<molten_fabric_execution::cluster_router::ClusterActorRouter> {
    let mut router = molten_fabric_execution::cluster_router::ClusterActorRouter::new(20).map_err(|e| e.to_string())?;
    router
        .commit_membership_epoch(committed_epoch(1, 1, 10, &["node-a", "node-b", "node-c"], &[]))
        .map_err(|e| e.to_string())?;
    let p = committed_placement(uri, "node-b", 1, 1)?;
    router.admit_committed_actor_placement(p, b"init=ok".to_vec(), 0).map_err(|e| e.to_string())?;
    Ok(router)
}

#[test]
fn actor_cluster_routing_dormant_wake_failover_rerouting_and_dedup() -> TestResult<()> {
    let uri = "actor://orders/cart-c3";
    let mut router = setup_router(uri)?;
    let mut handler = BoundedOrdersHandler::default();
    let mut transport = molten_fabric_execution::cluster_router::RecordingForwardTransport::new();

    // 1. Remote forwarded delivery from caller node-a -> owner node-b.
    let r1 = router
        .invoke_actor_uri(
            &molten_fabric_execution::cluster_router::ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: uri,
                logical_request_id: "req-1",
                payload: b"sku-gpu=1",
                now_tick: 1,
            },
            &mut handler,
            &mut transport,
        )
        .map_err(|e| e.to_string())?;
    assert!(r1.forwarded);
    assert_eq!(r1.owner_node, "node-b");
    assert_eq!(r1.outcome, molten_core::addressable_actor::ActorInvocationOutcomeClass::Committed);

    // 2. Sleep dormant and wake transparently on next invocation.
    let _cp = router.sleep_actor_dormant(uri).map_err(|e| e.to_string())?;
    assert!(router.is_actor_dormant(uri));
    let r2 = router
        .invoke_actor_uri(
            &molten_fabric_execution::cluster_router::ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: uri,
                logical_request_id: "req-2",
                payload: b"sku-nvme=2",
                now_tick: 2,
            },
            &mut handler,
            &mut transport,
        )
        .map_err(|e| e.to_string())?;
    assert!(r2.woke_from_snapshot);
    assert_eq!(r2.incarnation_id, 2);

    // 3. Owner crash -> Raft-committed failover rerouting node-b -> node-c + exact-once retry dedup.
    router
        .set_node_state("node-b", molten_fabric_execution::cluster_router::ClusterNodeState::Crashed)
        .map_err(|e| e.to_string())?;
    let mut replay_h = BoundedOrdersHandler::default();
    let failover = router
        .failover_actor_with_raft_epoch(
            molten_fabric_execution::cluster_router::RaftFailoverRequest {
                actor_uri: uri,
                next_epoch: committed_epoch(2, 2, 11, &["node-a", "node-c"], &["node-b"]),
                target_node: Some("node-c"),
                now_tick: 5,
            },
            &mut replay_h,
        )
        .map_err(|e| e.to_string())?;
    assert_eq!(failover.previous_owner, "node-b");
    assert_eq!(failover.new_owner, "node-c");
    assert_eq!(failover.new_fence, molten_core::addressable_actor::ActorIncarnationFence {
        placement_epoch: 2,
        incarnation_id: 3,
    });

    // Retry req-2 after failover reroutes to node-c and deduplicates with zero re-execution.
    let r2_dup = router
        .invoke_actor_uri(
            &molten_fabric_execution::cluster_router::ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: uri,
                logical_request_id: "req-2",
                payload: b"sku-nvme=2",
                now_tick: 6,
            },
            &mut handler,
            &mut transport,
        )
        .map_err(|e| e.to_string())?;
    assert!(r2_dup.deduplicated);
    assert_eq!(r2_dup.owner_node, "node-c");
    assert_eq!(r2_dup.outcome, molten_core::addressable_actor::ActorInvocationOutcomeClass::DeduplicatedReplay);
    assert_eq!(r2_dup.after_state_ref, r2.after_state_ref);
    assert_eq!(handler.applied, vec!["req-1", "req-2"]);

    // Planted negative: stale incarnation write from recovered old owner or old fence denies
    // fail-closed.
    let stale_fence_err = router.execute_fenced_write(
        &molten_fabric_execution::cluster_router::FencedWriteAttempt {
            actor_uri: uri,
            node_id: "node-c",
            presented_fence: molten_core::addressable_actor::ActorIncarnationFence {
                placement_epoch: 1,
                incarnation_id: 2,
            },
            logical_request_id: "req-stale",
            payload: b"sku-stale=1",
            now_tick: 7,
        },
        &mut handler,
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

    // Planted negative: dedup payload conflict on same logical_request_id denies fail-closed.
    let conflict_err = router.invoke_actor_uri(
        &molten_fabric_execution::cluster_router::ClusterInvocationRequest {
            caller_node: "node-a",
            actor_uri: uri,
            logical_request_id: "req-2",
            payload: b"sku-different=99",
            now_tick: 8,
        },
        &mut handler,
        &mut transport,
    );
    let is_conflict_denied = matches!(
        conflict_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::DedupPayloadConflict { .. })
    );
    assert!(is_conflict_denied, "expected DedupPayloadConflict, got {conflict_err:?}");

    let _ = emit_receipt(&ReceiptSpec {
        scenario: "actor_cluster_routing_failover_and_stale_incarnation",
        initial_state: "owner=node-b,epoch=1,inc=1",
        planted_fault: "owner_crash + stale_incarnation_fence + dedup_payload_conflict",
        observed_outcome: "rerouted=node-c,epoch=2,inc=3,dedup_exact=true,stale_denied=true,conflict_denied=true",
        pass_predicate: "rerouted_to_c && exact_once_dedup && stale_fence_denied && conflict_denied",
        is_passed: r2_dup.deduplicated && is_stale_fence_denied && is_conflict_denied,
    })?;
    Ok(())
}

#[test]
fn poison_message_oversized_envelope_advisory_placement_and_divergence_deny_fail_closed() -> TestResult<()> {
    // 1. Oversized URI namespace / key / logical_request_id bounds denied fail-closed.
    let long_ns = format!("actor://{}/k", "a".repeat(molten_core::addressable_actor::MAX_ACTOR_NAMESPACE_BYTES + 1));
    let is_long_ns_denied = matches!(
        molten_core::addressable_actor::ActorUri::parse(&long_ns),
        Err(molten_core::addressable_actor::ActorMeshIssue::MalformedNamespace)
    );
    assert!(is_long_ns_denied, "oversized namespace must deny with MalformedNamespace");
    let long_key =
        format!("actor://orders/{}", "k".repeat(molten_core::addressable_actor::MAX_ACTOR_URI_KEY_BYTES + 1));
    let is_long_key_denied = matches!(
        molten_core::addressable_actor::ActorUri::parse(&long_key),
        Err(molten_core::addressable_actor::ActorMeshIssue::MalformedKey)
    );
    assert!(is_long_key_denied, "oversized key must deny with MalformedKey");

    let uri_poison = "actor://orders/poison-case";
    let mut router = setup_router(uri_poison)?;
    let mut handler = BoundedOrdersHandler::default();
    let mut transport = molten_fabric_execution::cluster_router::RecordingForwardTransport::new();

    let long_req_id = "r".repeat(molten_core::addressable_actor::MAX_ACTOR_LOGICAL_REQUEST_ID_BYTES + 1);
    let req_bound_err = router.invoke_actor_uri(
        &molten_fabric_execution::cluster_router::ClusterInvocationRequest {
            caller_node: "node-a",
            actor_uri: uri_poison,
            logical_request_id: &long_req_id,
            payload: b"ok",
            now_tick: 1,
        },
        &mut handler,
        &mut transport,
    );
    let is_req_bound_denied = matches!(
        req_bound_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::InvalidActorUri { ref reason, .. }) if reason == molten_core::addressable_actor::ActorMeshIssue::MalformedLogicalRequestId.code()
    );
    assert!(is_req_bound_denied, "expected MalformedLogicalRequestId denial, got {req_bound_err:?}");

    // 2. Uncommitted advisory placement MUST be denied fail-closed.
    let advisory_placement = molten_core::addressable_actor::CommittedActorPlacement {
        schema: molten_core::addressable_actor::ACTOR_CLUSTER_PLACEMENT_SCHEMA.to_owned(),
        actor_uri: molten_core::addressable_actor::ActorUri::parse("actor://orders/advisory-only")
            .map_err(|e| format!("{e:?}"))?,
        owner_node: "node-b".to_owned(),
        fence: molten_core::addressable_actor::ActorIncarnationFence {
            placement_epoch: 1,
            incarnation_id: 1,
        },
        authority: molten_core::addressable_actor::ActorPlacementAuthority::AdvisoryUncommitted {
            source_node_id: "node-a".to_owned(),
            observed_epoch_hint: 1,
        },
    };
    let advisory_err = router.admit_committed_actor_placement(advisory_placement, Vec::new(), 1);
    let is_advisory_denied = matches!(
        advisory_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::UncommittedAdvisoryPlacement { .. })
    );
    assert!(is_advisory_denied, "expected UncommittedAdvisoryPlacement, got {advisory_err:?}");

    // 3. Oversized payload envelope (> MAX_ACTOR_ENVELOPE_BYTES) quarantines with budget capsule.
    let uri_over = "actor://orders/oversized-env";
    router
        .admit_committed_actor_placement(committed_placement(uri_over, "node-b", 1, 1)?, b"init".to_vec(), 0)
        .map_err(|e| e.to_string())?;
    let oversized_payload = vec![b'X'; MAX_ACTOR_ENVELOPE_BYTES + 1];
    let over_err = router.invoke_actor_uri(
        &molten_fabric_execution::cluster_router::ClusterInvocationRequest {
            caller_node: "node-a",
            actor_uri: uri_over,
            logical_request_id: "req-oversized",
            payload: &oversized_payload,
            now_tick: 2,
        },
        &mut handler,
        &mut transport,
    );
    let is_over_quarantined = matches!(
        over_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::Quarantined(ref cap))
            if cap.schema == molten_fabric_execution::cluster_router::QUARANTINE_CAPSULE_SCHEMA_V1 && cap.reason.kind_str() == "budget-exceeded"
    );
    assert!(is_over_quarantined, "oversized envelope must emit budget-exceeded quarantine capsule");

    // 4. Poison message (invalid command trap) quarantines actor and blocks subsequent invokes.
    let poison_err = router.invoke_actor_uri(
        &molten_fabric_execution::cluster_router::ClusterInvocationRequest {
            caller_node: "node-a",
            actor_uri: uri_poison,
            logical_request_id: "req-poison",
            payload: b"POISON:corrupt-order",
            now_tick: 3,
        },
        &mut handler,
        &mut transport,
    );
    let is_poison_quarantined = matches!(
        poison_err,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::Quarantined(ref cap))
            if cap.schema == molten_fabric_execution::cluster_router::QUARANTINE_CAPSULE_SCHEMA_V1
                && cap.reason.kind_str() == "actor-trap"
                && cap.capsule_ref.starts_with("blake3:")
    );
    assert!(is_poison_quarantined, "poison message must emit actor-trap quarantine capsule");
    let blocked_after = router.invoke_actor_uri(
        &molten_fabric_execution::cluster_router::ClusterInvocationRequest {
            caller_node: "node-a",
            actor_uri: uri_poison,
            logical_request_id: "req-after-poison",
            payload: b"healthy=1",
            now_tick: 4,
        },
        &mut handler,
        &mut transport,
    );
    let is_blocked_after = matches!(
        blocked_after,
        Err(molten_fabric_execution::cluster_router::ClusterRouterError::ActorQuarantined { .. })
    );
    assert!(is_blocked_after, "expected ActorQuarantined after poison trap, got {blocked_after:?}");

    // 5. Replay divergence during failover emits replay-divergence quarantine capsule.
    let uri_div = "actor://orders/divergence";
    router
        .admit_committed_actor_placement(committed_placement(uri_div, "node-b", 1, 1)?, b"init".to_vec(), 0)
        .map_err(|e| e.to_string())?;
    let _ = router
        .invoke_actor_uri(
            &molten_fabric_execution::cluster_router::ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: uri_div,
                logical_request_id: "cmd-div",
                payload: b"good=1",
                now_tick: 5,
            },
            &mut handler,
            &mut transport,
        )
        .map_err(|e| e.to_string())?;
    router
        .set_node_state("node-b", molten_fabric_execution::cluster_router::ClusterNodeState::Crashed)
        .map_err(|e| e.to_string())?;
    let mut bad_replay = BoundedOrdersHandler {
        applied: Vec::new(),
        corrupt_replay_on: Some("cmd-div".to_owned()),
    };
    let div_err = router.failover_actor_with_raft_epoch(
        molten_fabric_execution::cluster_router::RaftFailoverRequest {
            actor_uri: uri_div,
            next_epoch: committed_epoch(2, 2, 12, &["node-a", "node-c"], &["node-b"]),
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

    let _ = emit_receipt(&ReceiptSpec {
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
