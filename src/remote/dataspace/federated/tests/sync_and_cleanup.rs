//! Positive and negative tests for live record-pattern sync, atomic per-facet retraction,
//! old-session fencing, reconnect-before-expiry, and unauthorized/over-bound denial.
// r[verify molten.remote_dataspace.live_federated_mesh_sync]

use super::super::*;
use super::harness::*;

#[test]
fn live_record_pattern_sync_atomic_per_facet_retraction_and_reconnect_before_expiry() {
    let mut mesh = FederatedMeshHarness::new(
        &[("node-a", 11), ("node-b", 22), ("node-c", 33)],
        molten_dataspace_core::federated::FederatedInterestPolicy::default(),
    );
    mesh.connect_all();

    // Nodes A and C subscribe to `<service "db" _>` with capability-admitted record patterns.
    for observer_node in ["node-a", "node-c"] {
        mesh.nodes
            .get_mut(observer_node)
            .expect("node exists")
            .subscribe_authorized(molten_dataspace_core::federated::FederatedObserver {
                observer_node: observer_node.into(),
                facet_id: "watch-db".into(),
                pattern: service_pattern("db"),
            })
            .expect("record pattern subscription admitted");
    }

    // Node B asserts `<service "db" "ready">` on `facet-db` and `<service "cache" "ready">` on
    // sibling `facet-cache` over live Aspen-scoped `/iroh-gossip/1`.
    let now = mesh.now;
    let (_, db_actions) = mesh
        .nodes
        .get_mut("node-b")
        .expect("node-b")
        .assert_and_broadcast(make_assertion("node-b", "facet-db", 1, 100, service_value("db", "ready")), now)
        .expect("assert db");
    let (_, cache_actions) = mesh
        .nodes
        .get_mut("node-b")
        .expect("node-b")
        .assert_and_broadcast(make_assertion("node-b", "facet-cache", 1, 100, service_value("cache", "ready")), now)
        .expect("assert cache");
    let mut queue = std::collections::VecDeque::new();
    for act in db_actions.into_iter().chain(cache_actions) {
        queue.push_back(("node-b".to_owned(), act));
    }
    mesh.pump_gossip(queue);

    assert_eq!(mesh.nodes["node-a"].state().assertions().len(), 2);
    assert_eq!(mesh.nodes["node-c"].state().assertions().len(), 2);

    // Atomic per-facet disconnect on `facet-db` on node A retracts ONLY `facet-db` in one
    // `RuntimeTurnCause::Cleanup` turn while leaving sibling `facet-cache` intact.
    let cleanup = mesh
        .nodes
        .get_mut("node-a")
        .expect("node-a")
        .cleanup_facet(molten_dataspace_core::federated::FacetCleanupInput::Disconnect {
            origin_node: "node-b".into(),
            facet_id: "facet-db".into(),
            session_generation: 1,
        })
        .expect("atomic per-facet disconnect");
    assert_eq!(cleanup.turn_cause, molten_dataspace_core::journal::causality::RuntimeTurnCause::Cleanup);
    assert_eq!(cleanup.retracted_keys.len(), 1);
    assert_eq!(mesh.nodes["node-a"].state().assertions().len(), 1);

    // Delayed old-session generation 1 retransmission for `facet-db` is fenced and rejected.
    let stale_frame = FederatedGossipFrame::Assert(WireAssertion::from_core(&make_assertion(
        "node-b",
        "facet-db",
        1,
        150,
        service_value("db", "ready"),
    )));
    let err = mesh
        .nodes
        .get_mut("node-a")
        .expect("node-a")
        .handle_frame(stale_frame)
        .expect_err("old-session frame must be fenced");
    assert!(matches!(
        err,
        FederatedShellError::Core(molten_dataspace_core::federated::FederatedDataspaceError::StaleLeaseEpoch {
            min_epoch: 2,
            presented_epoch: 1,
            ..
        })
    ));

    // Reconnect-before-expiry on node C for `facet-db` advances generation 1 -> 2 atomically,
    // replacing `"ready"` with `"reconnected"` and fencing generation 1.
    let (handoff, handoff_actions) = mesh
        .nodes
        .get_mut("node-c")
        .expect("node-c")
        .reconnect_facet_before_expiry(
            "node-b",
            "facet-db",
            2,
            vec![make_assertion(
                "node-b",
                "facet-db",
                2,
                200,
                service_value("db", "reconnected"),
            )],
            now,
        )
        .expect("reconnect before expiry");
    assert_eq!(handoff.turn_cause, molten_dataspace_core::journal::causality::RuntimeTurnCause::Cleanup);
    assert_eq!(handoff.retracted_stale_keys.len(), 1);
    assert_eq!(handoff.admitted_count, 1);
    let mut handoff_q = std::collections::VecDeque::new();
    for act in handoff_actions {
        handoff_q.push_back(("node-c".to_owned(), act));
    }
    mesh.pump_gossip(handoff_q);

    // Node A now observes the new generation 2 `<service "db" "reconnected">` cleanly.
    assert!(
        mesh.nodes["node-a"]
            .state()
            .assertions()
            .values()
            .any(|a| a.value == service_value("db", "reconnected") && a.lease_epoch == 2)
    );
}

#[test]
fn unauthorized_namespace_or_over_bound_pattern_denied_fail_closed_with_zero_mutation() {
    let mut mesh = FederatedMeshHarness::new(
        &[("node-a", 41), ("node-b", 42)],
        molten_dataspace_core::federated::FederatedInterestPolicy::default(),
    );
    let before_assertions = mesh.nodes["node-a"].state().assertions().len();
    let before_observers = mesh.nodes["node-a"].state().observers().len();

    // Unauthorized namespace assertion (`<secrets "master">`) denied fail-closed before routing.
    let unauthorized_val =
        molten_dataspace_core::datum::RuntimeValue::new(molten_preserves_core::build::record("secrets", vec![
            molten_preserves_core::build::string("master"),
        ]));
    let bad_frame = FederatedGossipFrame::Assert(WireAssertion::from_core(&make_assertion(
        "node-b",
        "evil",
        1,
        100,
        unauthorized_val,
    )));
    let err = mesh
        .nodes
        .get_mut("node-a")
        .expect("node-a")
        .handle_frame(bad_frame)
        .expect_err("unauthorized namespace must be denied");
    assert!(matches!(
        err,
        FederatedShellError::Core(molten_dataspace_core::federated::FederatedDataspaceError::UnauthorizedOperation {
            action: "assert",
            ..
        })
    ));

    // Over-depth record pattern (> 4 levels) denied fail-closed before mutating observers.
    let mut deep = molten_dataspace_core::predicates::RuntimePattern::wildcard("leaf");
    for level in 0..5 {
        deep = molten_dataspace_core::predicates::RuntimePattern::record(format!("service-{level}"), vec![
            molten_dataspace_core::predicates::RecordPatternEntry {
                position: 0,
                pattern: Box::new(deep),
            },
        ]);
    }
    let err = mesh
        .nodes
        .get_mut("node-a")
        .expect("node-a")
        .subscribe_authorized(molten_dataspace_core::federated::FederatedObserver {
            observer_node: "node-a".into(),
            facet_id: "too-deep".into(),
            pattern: molten_dataspace_core::datum::RuntimeValue::new(deep.to_value()),
        })
        .expect_err("over-depth pattern must be denied");
    assert!(matches!(
        err,
        FederatedShellError::Core(
            molten_dataspace_core::federated::FederatedDataspaceError::InvalidInterestPattern { .. }
        )
    ));

    // Explicit plaintext PeerData injection into `/iroh-gossip/1` is always rejected.
    let leak_err = mesh.nodes["node-a"]
        .gossip()
        .reject_plaintext_peer_data_update(b"203.0.113.99:4433")
        .expect_err("plaintext PeerData injection must be forbidden");
    assert!(matches!(leak_err, FederatedShellError::PlaintextAddressForbidden { .. }));

    assert_eq!(mesh.nodes["node-a"].state().assertions().len(), before_assertions);
    assert_eq!(mesh.nodes["node-a"].state().observers().len(), before_observers);
}
