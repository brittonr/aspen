use super::*;

const NS_PERSONAL: &str = "continuity.personal.alice";
const NS_WORK: &str = "continuity.workspace.team";
const AUTHORITY_NODE: &str = "aspen-authority";

fn packed_record(label: &str, payload: &str) -> Vec<u8> {
    molten_preserves_core::writer::encode_canonical(&molten_preserves_core::build::record(label, vec![
        molten_preserves_core::build::string(payload),
    ]))
}

fn record_pattern(label: &str) -> Vec<u8> {
    let pattern = crate::predicates::RuntimePattern::record(label, vec![crate::predicates::RecordPatternEntry {
        position: 0,
        pattern: Box::new(crate::predicates::RuntimePattern::wildcard("payload")),
    }]);
    molten_preserves_core::writer::encode_canonical(&pattern.to_value())
}

fn setup_replica() -> ContinuityDataspaceReplica {
    let mut replica = ContinuityDataspaceReplica::new();
    replica
        .admit_namespace(
            ContinuityNamespaceDescriptor::standard(NS_PERSONAL, "onix-mesh-ext", 1, "cap.continuity.personal", 600)
                .with_authority_node(AUTHORITY_NODE),
        )
        .expect("admit personal namespace");
    replica
        .admit_namespace(
            ContinuityNamespaceDescriptor::standard(NS_WORK, "onix-mesh-ext", 1, "cap.continuity.work", 600)
                .with_authority_node(AUTHORITY_NODE),
        )
        .expect("admit work namespace");
    for (node, session, cap) in [
        ("tile-desktop", "sess-tile", "cap-tile"),
        ("rats-terminal", "sess-rats", "cap-rats"),
        ("rex-android", "sess-rex", "cap-rex"),
        ("onix-darwin", "sess-darwin", "cap-darwin"),
    ] {
        replica
            .admit_peer_grant(ContinuityPeerGrant::standard(node, session, NS_PERSONAL, cap, 5_000), 1)
            .expect("admit peer grant");
    }
    replica
}

fn envelope(
    namespace_id: &str,
    origin_node: &str,
    owner_session: &str,
    capability_id: &str,
    generation: u64,
    lease_epoch: u64,
    lease_expires_tick: u64,
    packed_bytes: Vec<u8>,
) -> ContinuityAssertionEnvelope {
    ContinuityAssertionEnvelope {
        namespace_id: namespace_id.to_string(),
        schema_ref: CONTINUITY_ASSERTION_SCHEMA_REF.to_string(),
        origin_node: origin_node.to_string(),
        owner_session: owner_session.to_string(),
        service_generation: generation,
        lease_epoch,
        lease_expires_tick,
        capability_id: capability_id.to_string(),
        packed_bytes,
    }
}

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
        let env = envelope(NS_PERSONAL, node, sess, cap, 1, 1, 500, packed_record(label, body));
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

    let wrong_ns = envelope(
        NS_WORK,
        "tile-desktop",
        "sess-tile",
        "cap-tile",
        1,
        1,
        500,
        packed_record("ClipboardAssertion", "cross-ns"),
    );
    let ns_err = replica.admit_assertion("tile-desktop", &wrong_ns, 10).expect_err("cross-namespace must deny");
    assert_eq!(ns_err.reason_code, "unauthorized-namespace");
    assert!(ns_err.receipt_ref.starts_with("blake3:"));

    let mut bad_schema = envelope(
        NS_PERSONAL,
        "tile-desktop",
        "sess-tile",
        "cap-tile",
        1,
        1,
        500,
        packed_record("ClipboardAssertion", "ok"),
    );
    bad_schema.schema_ref = "evil.undeclared.schema.v9".to_string();
    let schema_err = replica.admit_assertion("tile-desktop", &bad_schema, 10).expect_err("undeclared schema must deny");
    assert_eq!(schema_err.reason_code, "undeclared-schema-ref");

    let bad_label = envelope(
        NS_PERSONAL,
        "tile-desktop",
        "sess-tile",
        "cap-tile",
        1,
        1,
        500,
        packed_record("WaylandSurfaceWindow", "forbidden"),
    );
    let label_err = replica.admit_assertion("tile-desktop", &bad_label, 10).expect_err("undeclared label must deny");
    assert_eq!(label_err.reason_code, "undeclared-record-kind");

    let mut annotated = vec![0x85];
    annotated.extend_from_slice(&molten_preserves_core::writer::encode_canonical(
        &molten_preserves_core::build::string("ann"),
    ));
    annotated.extend_from_slice(&packed_record("ClipboardAssertion", "annotated"));
    let ann_env = envelope(NS_PERSONAL, "tile-desktop", "sess-tile", "cap-tile", 1, 1, 500, annotated);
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

// r[verify molten.remote_dataspace.lease_bound_convergent_retraction]
#[test]
fn disconnect_rotation_authority_loss_and_lease_expiry_retract_and_reject_stale_reassertions() {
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

    let clip = envelope(
        NS_PERSONAL,
        "tile-desktop",
        "sess-tile",
        "cap-tile",
        1,
        1,
        400,
        packed_record("ClipboardAssertion", "clip-1"),
    );
    replica.admit_assertion("tile-desktop", &clip, 10).expect("admit clip");
    let disc = replica
        .retract_owner_disconnect(
            "tile-desktop",
            &ContinuityDisconnectInput {
                namespace_id: NS_PERSONAL.to_string(),
                origin_node: "tile-desktop".to_string(),
                owner_session: "sess-tile".to_string(),
                generation: 1,
            },
            20,
        )
        .expect("disconnect retracts");
    assert_eq!(disc.receipt.trigger, ContinuityRetractionTrigger::OwnerDisconnect);
    assert_eq!(disc.receipt.retracted_assertion_refs.len(), 1);
    assert!(
        disc.notifications
            .iter()
            .any(|n| matches!(n, crate::federated::FederatedNotification::Retracted { .. }))
    );
    let stale_err = replica.admit_assertion("tile-desktop", &clip, 25).expect_err("delayed stale frame must reject");
    assert_eq!(stale_err.reason_code, "stale-generation");

    let clip_g2 = envelope(
        NS_PERSONAL,
        "tile-desktop",
        "sess-tile",
        "cap-tile",
        2,
        2,
        400,
        packed_record("ClipboardAssertion", "clip-g2"),
    );
    replica.admit_assertion("tile-desktop", &clip_g2, 30).expect("gen 2 admits");
    let rot = replica
        .retract_generation_rotation(
            "tile-desktop",
            &ContinuityGenerationRotationInput {
                namespace_id: NS_PERSONAL.to_string(),
                origin_node: "tile-desktop".to_string(),
                owner_session: "sess-tile".to_string(),
                superseded_generation: 2,
                new_generation: 3,
            },
            35,
        )
        .expect("rotation retracts");
    assert_eq!(rot.receipt.trigger, ContinuityRetractionTrigger::GenerationRotation);
    assert_eq!(
        replica.admit_assertion("tile-desktop", &clip_g2, 36).expect_err("gen 2 fenced").reason_code,
        "stale-generation"
    );
    let clip_g3 = envelope(
        NS_PERSONAL,
        "tile-desktop",
        "sess-tile",
        "cap-tile",
        3,
        3,
        400,
        packed_record("ClipboardAssertion", "clip-g3"),
    );
    replica.admit_assertion("tile-desktop", &clip_g3, 37).expect("gen 3 admits");

    let auth_loss = replica
        .retract_authority_loss(
            AUTHORITY_NODE,
            &ContinuityAuthorityLossInput {
                namespace_id: NS_PERSONAL.to_string(),
                origin_node: "tile-desktop".to_string(),
                owner_session: "sess-tile".to_string(),
                capability_id: "cap-tile".to_string(),
                revocation_epoch: 3,
                revoked_by_node: AUTHORITY_NODE.to_string(),
                reason: "biometric-lease-revoked".to_string(),
            },
            40,
        )
        .expect("authority loss retracts");
    assert_eq!(auth_loss.receipt.trigger, ContinuityRetractionTrigger::AuthorityLoss);
    let rev_retry = envelope(
        NS_PERSONAL,
        "tile-desktop",
        "sess-tile",
        "cap-tile",
        4,
        4,
        400,
        packed_record("ClipboardAssertion", "clip-g4"),
    );
    assert_eq!(
        replica
            .admit_assertion("tile-desktop", &rev_retry, 41)
            .expect_err("revoked cap must deny")
            .reason_code,
        "capability-revoked"
    );

    let ws = envelope(
        NS_PERSONAL,
        "rats-terminal",
        "sess-rats",
        "cap-rats",
        1,
        1,
        100,
        packed_record("WorkspaceContinuityAssertion", "ws-1"),
    );
    replica.admit_assertion("rats-terminal", &ws, 50).expect("admit ws");
    let expired = replica.expire_leases(100).expect("expire leases at tick 100");
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0].receipt.trigger, ContinuityRetractionTrigger::LeaseExpiry);
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 0);
    assert_eq!(
        replica.admit_assertion("rats-terminal", &ws, 101).expect_err("expired lease denies").reason_code,
        "lease-expired"
    );
}

// r[verify molten.remote_dataspace.continuity_namespaces]
// r[verify molten.remote_dataspace.lease_bound_convergent_retraction]
#[test]
fn spoofed_origin_unauthenticated_retraction_u64_max_fence_and_perpetual_grants_are_denied() {
    let mut replica = setup_replica();
    let victim_env = envelope(
        NS_PERSONAL,
        "rats-terminal",
        "sess-rats",
        "cap-rats",
        1,
        1,
        400,
        packed_record("WorkspaceContinuityAssertion", "victim-ws"),
    );

    // 1. Peer A forwarding a Peer B origin envelope denies fail-closed.
    let spoof_err = replica
        .admit_assertion("tile-desktop", &victim_env, 10)
        .expect_err("relaying peer spoofing another origin must deny");
    assert_eq!(spoof_err.reason_code, "spoofed-origin-sender");
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 0);

    // Admit genuine victim assertion.
    replica.admit_assertion("rats-terminal", &victim_env, 10).expect("victim admits");
    let before_hash = replica.state_hash();

    // 2. Rogue peer cannot forge disconnect, generation rotation, or authority loss for victim.
    let rogue_disc = ContinuityReplicationEvent::OwnerDisconnect(ContinuityDisconnectInput {
        namespace_id: NS_PERSONAL.to_string(),
        origin_node: "rats-terminal".to_string(),
        owner_session: "sess-rats".to_string(),
        generation: 1,
    });
    assert_eq!(
        replica
            .apply_replicated_event("tile-desktop", &rogue_disc, 15)
            .expect_err("rogue disconnect must deny")
            .reason_code,
        "unauthorized-retraction"
    );

    let rogue_auth = ContinuityReplicationEvent::AuthorityLoss(ContinuityAuthorityLossInput {
        namespace_id: NS_PERSONAL.to_string(),
        origin_node: "rats-terminal".to_string(),
        owner_session: "sess-rats".to_string(),
        capability_id: "cap-rats".to_string(),
        revocation_epoch: 1,
        revoked_by_node: "tile-desktop".to_string(),
        reason: "rogue-dos".to_string(),
    });
    assert_eq!(
        replica
            .apply_replicated_event("tile-desktop", &rogue_auth, 16)
            .expect_err("rogue revocation must deny")
            .reason_code,
        "unauthorized-retraction"
    );

    // 3. Even an admitted authority cannot poison fences with revocation_epoch = u64::MAX.
    let max_epoch_attack = ContinuityReplicationEvent::AuthorityLoss(ContinuityAuthorityLossInput {
        namespace_id: NS_PERSONAL.to_string(),
        origin_node: "rats-terminal".to_string(),
        owner_session: "sess-rats".to_string(),
        capability_id: "cap-rats".to_string(),
        revocation_epoch: u64::MAX,
        revoked_by_node: AUTHORITY_NODE.to_string(),
        reason: "saturation-dos".to_string(),
    });
    assert_eq!(
        replica
            .apply_replicated_event(AUTHORITY_NODE, &max_epoch_attack, 17)
            .expect_err("u64::MAX fence jump must deny")
            .reason_code,
        "fence-jump-out-of-bounds"
    );

    // 4. Huge generation rotation jump denies and leaves victim state untouched.
    let big_rot = ContinuityReplicationEvent::GenerationRotation(ContinuityGenerationRotationInput {
        namespace_id: NS_PERSONAL.to_string(),
        origin_node: "rats-terminal".to_string(),
        owner_session: "sess-rats".to_string(),
        superseded_generation: 1,
        new_generation: 99,
    });
    assert_eq!(
        replica
            .apply_replicated_event("rats-terminal", &big_rot, 18)
            .expect_err("non-adjacent rotation jump must deny")
            .reason_code,
        "fence-jump-out-of-bounds"
    );
    assert_eq!(replica.state_hash(), before_hash);
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 1);

    // 5. Perpetual grant (u64::MAX) and grant capacity overflow deny fail-closed.
    let perpetual = ContinuityPeerGrant::standard("evil-node", "sess-evil", NS_PERSONAL, "cap-evil", u64::MAX);
    assert!(matches!(
        replica.admit_peer_grant(perpetual, 20),
        Err(ContinuityDataspaceError::InvalidGrantTtl { .. })
    ));

    let mut cap_replica = ContinuityDataspaceReplica::new();
    cap_replica
        .admit_namespace(ContinuityNamespaceDescriptor::standard(NS_PERSONAL, "onix-mesh-ext", 1, "cap.scope", 600))
        .expect("admit ns");
    for idx in 0..MAX_CONTINUITY_GRANTS {
        cap_replica
            .admit_peer_grant(
                ContinuityPeerGrant::standard(
                    format!("peer-{idx}"),
                    format!("sess-{idx}"),
                    NS_PERSONAL,
                    format!("cap-{idx}"),
                    500,
                ),
                10,
            )
            .expect("grant within ceiling");
    }
    let overflow = ContinuityPeerGrant::standard("peer-overflow", "sess-overflow", NS_PERSONAL, "cap-overflow", 500);
    assert_eq!(
        cap_replica.admit_peer_grant(overflow, 10),
        Err(ContinuityDataspaceError::CapacityExceeded("grants"))
    );
}

// r[verify molten.remote_dataspace.continuity_namespaces]
// r[verify molten.remote_dataspace.lease_bound_convergent_retraction]
#[test]
fn live_and_simulated_partition_reconciliation_converge_to_identical_state_hash() {
    let ev_clip = ContinuityReplicationEvent::Assert(envelope(
        NS_PERSONAL,
        "tile-desktop",
        "sess-tile",
        "cap-tile",
        1,
        1,
        300,
        packed_record("ClipboardAssertion", "shared-clip"),
    ));
    let ev_ws = ContinuityReplicationEvent::Assert(envelope(
        NS_PERSONAL,
        "rats-terminal",
        "sess-rats",
        "cap-rats",
        1,
        1,
        300,
        packed_record("WorkspaceContinuityAssertion", "shared-ws"),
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

// r[verify molten.remote_dataspace.lease_bound_convergent_retraction]
#[test]
fn revocation_at_denylist_capacity_prunes_stale_removes_grant_and_denies_reassert() {
    let mut replica = setup_replica();
    let ws = envelope(
        NS_PERSONAL,
        "rats-terminal",
        "sess-rats",
        "cap-rats",
        1,
        1,
        500,
        packed_record("WorkspaceContinuityAssertion", "live-ws"),
    );
    replica.admit_assertion("rats-terminal", &ws, 10).expect("admit live ws");

    // Fill the revocation denylist to exact capacity with stale capabilities whose grants are gone.
    for idx in 0..MAX_CONTINUITY_REVOKED_CAPABILITIES {
        replica.insert_revoked_capability(format!("stale-cap-{idx}")).expect("fill denylist to capacity");
    }
    assert_eq!(replica.revoked_capabilities.len(), MAX_CONTINUITY_REVOKED_CAPABILITIES);

    // Revoking a live capability at full denylist capacity MUST NOT fail open:
    // it prunes stale entries, removes the matching grant, retracts live assertions, and records the
    // revocation.
    let outcome = replica
        .retract_authority_loss(
            AUTHORITY_NODE,
            &ContinuityAuthorityLossInput {
                namespace_id: NS_PERSONAL.to_string(),
                origin_node: "rats-terminal".to_string(),
                owner_session: "sess-rats".to_string(),
                capability_id: "cap-rats".to_string(),
                revocation_epoch: 1,
                revoked_by_node: AUTHORITY_NODE.to_string(),
                reason: "revoked-at-full-denylist".to_string(),
            },
            20,
        )
        .expect("revocation at denylist capacity must succeed fail-closed");
    assert_eq!(outcome.receipt.retracted_assertion_refs.len(), 1);
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 0);

    // Re-asserting even with a strictly newer generation & lease epoch MUST be denied.
    let retry = envelope(
        NS_PERSONAL,
        "rats-terminal",
        "sess-rats",
        "cap-rats",
        2,
        2,
        500,
        packed_record("WorkspaceContinuityAssertion", "resurrected-ws"),
    );
    let err = replica
        .admit_assertion("rats-terminal", &retry, 25)
        .expect_err("re-assert after revocation must deny");
    assert_eq!(err.reason_code, "capability-revoked");
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 0);
}
