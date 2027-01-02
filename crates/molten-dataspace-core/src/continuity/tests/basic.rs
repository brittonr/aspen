use super::*;

// r[verify molten.remote_dataspace.continuity_namespaces]
#[test]
fn admitted_continuity_assertions_replicate_across_heterogeneous_peers_and_answer_lens_queries() {
    let mut replica = setup_replica();
    replica
        .subscribe_namespace(ContinuityQueryInput {
            peer_node: "onix-darwin",
            owner_session: "sess-darwin",
            namespace_id: NS_PERSONAL,
            pattern_bytes: &record_pattern("ClipboardAssertion"),
            now_tick: 10,
        })
        .expect("darwin subscribes");

    let cases = [
        ("tile-desktop", "sess-tile", "cap-tile", "ClipboardAssertion", "opaque-clip-blob-ref"),
        ("rats-terminal", "sess-rats", "cap-rats", "WorkspaceContinuityAssertion", "opaque-ws-ref"),
        ("rex-android", "sess-rex", "cap-rex", "ConvergenceAssertion", "opaque-conv-ref"),
        ("onix-darwin", "sess-darwin", "cap-darwin", "LeaseRequestAssertion", "opaque-lease-ref"),
    ];
    for (idx, (node, sess, cap, label, body)) in cases.into_iter().enumerate() {
        let env = peer_envelope(
            NS_PERSONAL,
            (node, sess, cap),
            (1, 1, 500),
            packed_record(PackedRecordSpec {
                label: label,
                payload: body,
            }),
        );
        let outcome = replica.admit_assertion(node, &env, 10 + idx as u64).expect("admit continuity assertion");
        assert!(outcome.assertion_ref.starts_with("blake3:"));
        if label == "ClipboardAssertion" {
            assert!(outcome.notifications.iter().any(|n| matches!(
                n,
                crate::federated::FederatedNotification::Asserted { observer_node, .. } if observer_node == "onix-darwin"
            )));
        }
    }
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 4);
    assert_eq!(replica.active_assertion_count(NS_WORK), 0);

    let lens_hits = replica
        .query_lens(ContinuityQueryInput {
            peer_node: "rex-android",
            owner_session: "sess-rex",
            namespace_id: NS_PERSONAL,
            pattern_bytes: &record_pattern("WorkspaceContinuityAssertion"),
            now_tick: 20,
        })
        .expect("lens query");
    assert_eq!(lens_hits.len(), 1);
}

// r[verify molten.remote_dataspace.continuity_namespaces]
#[test]
fn cross_namespace_undeclared_schema_and_noncanonical_assertions_deny_without_mutating_state() {
    let mut replica = setup_replica();
    let before_hash = replica.state_hash();
    let tile = ("tile-desktop", "sess-tile", "cap-tile");

    let wrong_ns = peer_envelope(
        NS_WORK,
        tile,
        (1, 1, 500),
        packed_record(PackedRecordSpec {
            label: "ClipboardAssertion",
            payload: "cross-ns",
        }),
    );
    let ns_err = replica.admit_assertion("tile-desktop", &wrong_ns, 10).expect_err("cross-namespace must deny");
    assert_eq!(ns_err.reason_code, "unauthorized-namespace");
    assert!(ns_err.receipt_ref.starts_with("blake3:"));

    let mut bad_schema = peer_envelope(
        NS_PERSONAL,
        tile,
        (1, 1, 500),
        packed_record(PackedRecordSpec {
            label: "ClipboardAssertion",
            payload: "ok",
        }),
    );
    bad_schema.schema_ref = "evil.undeclared.schema.v9".to_string();
    let schema_err = replica.admit_assertion("tile-desktop", &bad_schema, 10).expect_err("undeclared schema must deny");
    assert_eq!(schema_err.reason_code, "undeclared-schema-ref");

    let bad_label = peer_envelope(
        NS_PERSONAL,
        tile,
        (1, 1, 500),
        packed_record(PackedRecordSpec {
            label: "WaylandSurfaceWindow",
            payload: "forbidden",
        }),
    );
    let label_err = replica.admit_assertion("tile-desktop", &bad_label, 10).expect_err("undeclared label must deny");
    assert_eq!(label_err.reason_code, "undeclared-record-kind");

    let mut annotated = vec![0x85];
    annotated.extend_from_slice(&molten_preserves_core::writer::encode_canonical(
        &molten_preserves_core::build::string("ann"),
    ));
    annotated.extend_from_slice(&packed_record(PackedRecordSpec {
        label: "ClipboardAssertion",
        payload: "annotated",
    }));
    let ann_env = peer_envelope(NS_PERSONAL, tile, (1, 1, 500), annotated);
    let ann_err = replica.admit_assertion("tile-desktop", &ann_env, 10).expect_err("annotated bytes must deny");
    assert_eq!(ann_err.reason_code, "noncanonical-or-oversized-payload");

    let lens_err = replica
        .query_lens(ContinuityQueryInput {
            peer_node: "tile-desktop",
            owner_session: "sess-tile",
            namespace_id: NS_WORK,
            pattern_bytes: &record_pattern("ClipboardAssertion"),
            now_tick: 10,
        })
        .expect_err("cross-namespace lens query must deny");
    assert_eq!(lens_err.reason_code, "unauthorized-namespace");

    assert_eq!(replica.state_hash(), before_hash);
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 0);
}

// r[verify molten.remote_dataspace.continuity_namespaces]
// r[verify molten.remote_dataspace.lease_bound_convergent_retraction]
#[test]
fn live_and_simulated_partition_reconciliation_converge_to_identical_state_hash() {
    let ev_clip = ContinuityReplicationEvent::Assert(peer_envelope(
        NS_PERSONAL,
        ("tile-desktop", "sess-tile", "cap-tile"),
        (1, 1, 300),
        packed_record(PackedRecordSpec {
            label: "ClipboardAssertion",
            payload: "shared-clip",
        }),
    ));
    let ev_ws = ContinuityReplicationEvent::Assert(peer_envelope(
        NS_PERSONAL,
        ("rats-terminal", "sess-rats", "cap-rats"),
        (1, 1, 300),
        packed_record(PackedRecordSpec {
            label: "WorkspaceContinuityAssertion",
            payload: "shared-ws",
        }),
    ));
    let ev_disc = ContinuityReplicationEvent::OwnerDisconnect(ContinuityDisconnectInput {
        namespace_id: NS_PERSONAL.to_string(),
        origin_node: "tile-desktop".to_string(),
        owner_session: "sess-tile".to_string(),
        generation: 1,
    });

    let mut live_a = setup_replica();
    let mut live_b = setup_replica();
    for (sender, tick, ev) in [
        ("tile-desktop", 10, &ev_clip),
        ("rats-terminal", 12, &ev_ws),
        ("tile-desktop", 20, &ev_disc),
    ] {
        live_a.apply_replicated_event(sender, ev, tick).expect("live_a");
        live_b.apply_replicated_event(sender, ev, tick).expect("live_b");
    }
    assert_eq!(live_a.state_hash(), live_b.state_hash());

    let mut sim_partitioned = setup_replica();
    sim_partitioned.apply_replicated_event("rats-terminal", &ev_ws, 12).expect("sim ws");
    sim_partitioned.apply_replicated_event("tile-desktop", &ev_disc, 20).expect("sim disconnect");
    let delayed_err = sim_partitioned
        .apply_replicated_event("tile-desktop", &ev_clip, 25)
        .expect_err("delayed stale clip after partition must be rejected");
    assert_eq!(delayed_err.reason_code, "stale-generation");

    assert_eq!(sim_partitioned.state_hash(), live_a.state_hash());
    assert_eq!(sim_partitioned.active_assertion_count(NS_PERSONAL), 1);
}
