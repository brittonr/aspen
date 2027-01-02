//! Positive end-to-end verification tests for location-transparent generic
//! `actor://<namespace>/<key>` cluster routing, dormant snapshot wake, Raft failover,
//! and exactly-once retry deduplication.
//!
//! r[verify molten.addressable_actor.location_transparent_cluster_mesh]
//! r[verify molten.fabric_membership.live_liveness_and_epoch_placement]

use super::super::*;

/// Non-counter stateful actor handler (`actor://orders/cart-42`) storing canonical
/// newline-separated order line items (`<sku>=<qty>`).
#[derive(Default)]
pub(super) struct OrderCartHandler {
    pub(super) applied_requests: Vec<String>,
}

impl ClusterActorHandler for OrderCartHandler {
    fn apply(&mut self, state: &[u8], command_id: &str, payload: &[u8]) -> Result<ActorStepResult, QuarantineReason> {
        let mut lines: Vec<String> = String::from_utf8(state.to_vec())
            .map_err(|_| QuarantineReason::ActorTrap {
                detail: "corrupt-cart-utf8".to_string(),
            })?
            .lines()
            .filter(|line| !line.is_empty())
            .map(ToString::to_string)
            .collect();
        let entry = String::from_utf8(payload.to_vec()).map_err(|_| QuarantineReason::ActorTrap {
            detail: "invalid-payload-utf8".to_string(),
        })?;
        lines.push(entry);
        self.applied_requests.push(command_id.to_string());
        let new_state = lines.join("\n").into_bytes();
        let output_ref = super::super::digest::blake3_ref(&new_state);
        assert!(!self.applied_requests.is_empty());
        assert!(!output_ref.is_empty());
        Ok(ActorStepResult {
            effect_request_ref: super::super::digest::blake3_ref(command_id.as_bytes()),
            effect_response_ref: output_ref.clone(),
            output_ref,
            new_state,
        })
    }
}

pub(super) struct EpochSpec<'a> {
    pub(super) membership_epoch: u64,
    pub(super) placement_epoch: u64,
    pub(super) fencing_token: u64,
    pub(super) active_nodes: &'a [&'a str],
    pub(super) unavailable_nodes: &'a [&'a str],
}

pub(super) struct PlacementSpec<'a> {
    pub(super) uri: &'a str,
    pub(super) owner: &'a str,
    pub(super) placement_epoch: u64,
    pub(super) incarnation_id: u64,
}

pub(super) fn committed_epoch(spec: EpochSpec<'_>) -> molten_core::fabric_membership::CommittedEpochToken {
    molten_core::fabric_membership::CommittedEpochToken {
        schema: molten_core::fabric_membership::COMMITTED_EPOCH_TOKEN_SCHEMA.to_string(),
        membership_epoch: spec.membership_epoch,
        placement_epoch: spec.placement_epoch,
        raft_term: 4,
        raft_log_index: spec.placement_epoch.saturating_mul(100),
        fencing_token: spec.fencing_token,
        commit_receipt_ref: super::super::digest::blake3_ref(
            format!("raft-epoch-{}-{}", spec.membership_epoch, spec.placement_epoch).as_bytes(),
        ),
        active_nodes: spec.active_nodes.iter().map(|node| (*node).to_string()).collect(),
        unavailable_nodes: spec.unavailable_nodes.iter().map(|node| (*node).to_string()).collect(),
    }
}

pub(super) fn committed_actor_placement(
    spec: PlacementSpec<'_>,
) -> molten_core::addressable_actor::CommittedEntityPlacement {
    molten_core::addressable_actor::CommittedEntityPlacement {
        schema: molten_core::addressable_actor::ACTOR_CLUSTER_PLACEMENT_SCHEMA.to_string(),
        actor_uri: molten_core::addressable_actor::EntityLocator::parse(spec.uri).expect("valid actor uri"),
        owner_node: spec.owner.to_string(),
        fence: molten_core::addressable_actor::EntityIncarnationFence {
            placement_epoch: spec.placement_epoch,
            incarnation_id: spec.incarnation_id,
        },
        authority: molten_core::addressable_actor::EntityPlacementAuthority::CommittedRaft {
            membership_epoch: spec.placement_epoch,
            raft_term: 4,
            raft_log_index: spec.placement_epoch.saturating_mul(100),
            commit_receipt_ref: super::super::digest::blake3_ref(
                format!("raft-place-{}-{}-{}", spec.uri, spec.owner, spec.placement_epoch).as_bytes(),
            ),
        },
    }
}

pub(super) fn setup_orders_cluster() -> ClusterActorRouter {
    let mut router = ClusterActorRouter::new(20).expect("router");
    let epoch_1 = committed_epoch(EpochSpec {
        membership_epoch: 1,
        placement_epoch: 1,
        fencing_token: 10,
        active_nodes: &["node-a", "node-b", "node-c"],
        unavailable_nodes: &[],
    });
    router.commit_membership_epoch(epoch_1).expect("commit epoch 1");
    let placement_b = committed_actor_placement(PlacementSpec {
        uri: "actor://orders/cart-42",
        owner: "node-b",
        placement_epoch: 1,
        incarnation_id: 1,
    });
    router
        .admit_committed_actor_placement(placement_b, b"init=cart-42".to_vec(), 0)
        .expect("admit orders actor");
    assert!(router.committed_epoch().is_some());
    assert!(router.actor_placement("actor://orders/cart-42").is_some());
    router
}

#[test]
fn generic_orders_actor_forwards_remotely_and_wakes_from_dormant_snapshot() {
    let mut router = setup_orders_cluster();
    let mut handler = OrderCartHandler::default();
    let mut transport = RecordingForwardTransport::new();

    let r1 = router
        .invoke_actor_uri(
            &ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: "actor://orders/cart-42",
                logical_request_id: "req-1",
                payload: b"sku-laptop=1",
                now_tick: 1,
            },
            &mut handler,
            &mut transport,
        )
        .expect("remote invoke req-1");
    assert!(r1.forwarded);
    assert!(!r1.woke_from_snapshot);
    assert!(!r1.deduplicated);
    assert_eq!(r1.owner_node, "node-b");
    assert_eq!(r1.outcome, molten_core::addressable_actor::EntityInvocationOutcomeClass::Committed);
    assert_eq!(transport.frames().len(), 1);
    assert_eq!(transport.frames()[0].target_owner_node, "node-b");

    let checkpoint = router.sleep_actor_dormant("actor://orders/cart-42").expect("sleep dormant");
    assert!(router.is_actor_dormant("actor://orders/cart-42"));
    assert_eq!(checkpoint.state_ref, r1.after_state_ref);

    let r2 = router
        .invoke_actor_uri(
            &ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: "actor://orders/cart-42",
                logical_request_id: "req-2",
                payload: b"sku-mouse=2",
                now_tick: 2,
            },
            &mut handler,
            &mut transport,
        )
        .expect("wake and invoke req-2");
    assert!(r2.woke_from_snapshot);
    assert!(!router.is_actor_dormant("actor://orders/cart-42"));
    assert_eq!(r2.incarnation_id, 2);
    assert_eq!(handler.applied_requests, vec!["req-1", "req-2"]);
}

fn verify_post_failover_dedup_and_commit(
    router: &mut ClusterActorRouter,
    handler: &mut OrderCartHandler,
    transport: &mut RecordingForwardTransport,
    r1: &ClusterInvocationReceipt,
) {
    let r1_retry = router
        .invoke_actor_uri(
            &ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: "actor://orders/cart-42",
                logical_request_id: "req-1",
                payload: b"sku-laptop=1",
                now_tick: 6,
            },
            handler,
            transport,
        )
        .expect("deduplicated retry req-1");
    assert!(r1_retry.deduplicated);
    assert!(r1_retry.forwarded);
    assert_eq!(r1_retry.owner_node, "node-c");
    assert_eq!(r1_retry.outcome, molten_core::addressable_actor::EntityInvocationOutcomeClass::DeduplicatedReplay);
    assert_eq!(r1_retry.after_state_ref, r1.after_state_ref);
    assert_eq!(r1_retry.output_ref, r1.output_ref);
    assert_eq!(r1_retry.dedup_key, r1.dedup_key);
    assert_eq!(handler.applied_requests, vec!["req-1"]);

    let r2 = router
        .invoke_actor_uri(
            &ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: "actor://orders/cart-42",
                logical_request_id: "req-2",
                payload: b"sku-dock=1",
                now_tick: 7,
            },
            handler,
            transport,
        )
        .expect("invoke req-2 on node-c");
    assert_eq!(r2.owner_node, "node-c");
    assert_eq!(r2.placement_epoch, 2);
    assert_eq!(r2.incarnation_id, 2);
    assert_eq!(handler.applied_requests, vec!["req-1", "req-2"]);
    let final_state = String::from_utf8(router.snapshot("actor://orders/cart-42").expect("snap").state_bytes.clone())
        .expect("utf8 state");
    assert_eq!(final_state, "init=cart-42\nsku-laptop=1\nsku-dock=1");
}

#[test]
fn generic_orders_actor_survives_owner_crash_failover_and_deduplicates_retry_exactly_once() {
    let mut router = setup_orders_cluster();
    let mut handler = OrderCartHandler::default();
    let mut transport = RecordingForwardTransport::new();

    let r1 = router
        .invoke_actor_uri(
            &ClusterInvocationRequest {
                caller_node: "node-a",
                actor_uri: "actor://orders/cart-42",
                logical_request_id: "req-1",
                payload: b"sku-laptop=1",
                now_tick: 1,
            },
            &mut handler,
            &mut transport,
        )
        .expect("commit req-1");

    router.set_node_state("node-b", ClusterNodeState::Crashed).expect("crash node-b");
    let epoch_2 = committed_epoch(EpochSpec {
        membership_epoch: 2,
        placement_epoch: 2,
        fencing_token: 11,
        active_nodes: &["node-a", "node-c"],
        unavailable_nodes: &["node-b"],
    });
    let mut replay_handler = OrderCartHandler::default();
    let failover = router
        .failover_actor_with_raft_epoch(
            RaftFailoverRequest {
                actor_uri: "actor://orders/cart-42",
                next_epoch: epoch_2,
                target_node: Some("node-c"),
                now_tick: 5,
            },
            &mut replay_handler,
        )
        .expect("raft failover to node-c");
    assert_eq!(failover.previous_owner, "node-b");
    assert_eq!(failover.new_owner, "node-c");
    assert_eq!(failover.new_fence, molten_core::addressable_actor::EntityIncarnationFence {
        placement_epoch: 2,
        incarnation_id: 2,
    });
    assert!(failover.woke_from_snapshot);
    assert_eq!(failover.replayed_entries, 1);

    verify_post_failover_dedup_and_commit(&mut router, &mut handler, &mut transport, &r1);
}
