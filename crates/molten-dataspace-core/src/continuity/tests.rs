use molten_preserves_core::build;
use molten_preserves_core::writer::encode_canonical;

use super::*;
use crate::federated::FederatedNotification;
use crate::predicates::RecordPatternEntry;
use crate::predicates::RuntimePattern;

const NS_PERSONAL: &str = "continuity.personal.alice";
const NS_WORK: &str = "continuity.workspace.team";

fn packed_record(label: &str, payload: &str) -> Vec<u8> {
    encode_canonical(&build::record(label, vec![build::string(payload)]))
}

fn record_pattern(label: &str) -> Vec<u8> {
    let pattern = RuntimePattern::record(label, vec![RecordPatternEntry {
        position: 0,
        pattern: Box::new(RuntimePattern::wildcard("payload")),
    }]);
    encode_canonical(&pattern.to_value())
}

fn setup_replica() -> ContinuityDataspaceReplica {
    let mut replica = ContinuityDataspaceReplica::new();
    replica
        .admit_namespace(ContinuityNamespaceDescriptor::standard(
            NS_PERSONAL,
            "onix-mesh-ext",
            1,
            "cap.continuity.personal",
            600,
        ))
        .expect("admit personal namespace");
    replica
        .admit_namespace(ContinuityNamespaceDescriptor::standard(
            NS_WORK,
            "onix-mesh-ext",
            1,
            "cap.continuity.work",
            600,
        ))
        .expect("admit work namespace");
    for (node, session, cap) in [
        ("tile-desktop", "sess-tile", "cap-tile"),
        ("rats-terminal", "sess-rats", "cap-rats"),
        ("rex-android", "sess-rex", "cap-rex"),
        ("onix-darwin", "sess-darwin", "cap-darwin"),
    ] {
        replica
            .admit_peer_grant(ContinuityPeerGrant::standard(node, session, NS_PERSONAL, cap, 5_000))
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
        let outcome = replica.admit_assertion(&env, 10 + idx as u64).expect("admit continuity assertion");
        assert!(outcome.assertion_ref.starts_with("blake3:"));
        if label == "ClipboardAssertion" {
            assert!(outcome.notifications.iter().any(|n| matches!(
                n,
                FederatedNotification::Asserted { observer_node, .. } if observer_node == "onix-darwin"
            )));
        }
    }
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 4);
    assert_eq!(replica.active_assertion_count(NS_WORK), 0);

    // Bounded onix.mesh.lens.v1 query returns matching WorkspaceContinuityAssertion in NS_PERSONAL
    // only.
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

    // 1. Cross-namespace assertion denies fail-closed.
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
    let ns_err = replica.admit_assertion(&wrong_ns, 10).expect_err("cross-namespace must deny");
    assert_eq!(ns_err.reason_code, "unauthorized-namespace");
    assert!(ns_err.receipt_ref.starts_with("blake3:"));

    // 2. Undeclared schema ref denies fail-closed.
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
    let schema_err = replica.admit_assertion(&bad_schema, 10).expect_err("undeclared schema must deny");
    assert_eq!(schema_err.reason_code, "undeclared-schema-ref");

    // 3. Undeclared record label denies fail-closed.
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
    let label_err = replica.admit_assertion(&bad_label, 10).expect_err("undeclared record kind must deny");
    assert_eq!(label_err.reason_code, "undeclared-record-kind");

    // 4. Annotated Preserves payload denies fail-closed.
    let mut annotated = vec![0x85];
    annotated.extend_from_slice(&encode_canonical(&build::string("ann")));
    annotated.extend_from_slice(&packed_record("ClipboardAssertion", "annotated"));
    let ann_env = envelope(NS_PERSONAL, "tile-desktop", "sess-tile", "cap-tile", 1, 1, 500, annotated);
    let ann_err = replica.admit_assertion(&ann_env, 10).expect_err("annotated bytes must deny");
    assert_eq!(ann_err.reason_code, "noncanonical-or-oversized-payload");

    // 5. Cross-namespace lens query denies fail-closed.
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

    // Dataspace state remained completely unmutated.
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

    // 1. Owner disconnect retracts and fences superseded generation.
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
    replica.admit_assertion(&clip, 10).expect("admit clip");
    let disc = replica
        .retract_owner_disconnect(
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
    assert!(disc.notifications.iter().any(|n| matches!(n, FederatedNotification::Retracted { .. })));
    let stale_err = replica.admit_assertion(&clip, 25).expect_err("delayed stale frame must reject");
    assert_eq!(stale_err.reason_code, "stale-generation");

    // 2. Generation rotation retracts gen 2 and rejects gen 2 while admitting gen 3.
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
    replica.admit_assertion(&clip_g2, 30).expect("gen 2 admits");
    let rot = replica
        .retract_generation_rotation(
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
    assert_eq!(replica.admit_assertion(&clip_g2, 36).expect_err("gen 2 fenced").reason_code, "stale-generation");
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
    replica.admit_assertion(&clip_g3, 37).expect("gen 3 admits");

    // 3. Authority loss retracts and permanently blocks revoked capability.
    let auth_loss = replica
        .retract_authority_loss(
            &ContinuityAuthorityLossInput {
                namespace_id: NS_PERSONAL.to_string(),
                origin_node: "tile-desktop".to_string(),
                owner_session: "sess-tile".to_string(),
                capability_id: "cap-tile".to_string(),
                revocation_epoch: 3,
                revoked_by_node: "aspen-authority".to_string(),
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
        replica.admit_assertion(&rev_retry, 41).expect_err("revoked cap must deny").reason_code,
        "capability-revoked"
    );

    // 4. Lease expiry via injected logical time retracts expired assertions and blocks expired
    //    re-assert.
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
    replica.admit_assertion(&ws, 50).expect("admit ws");
    let expired = replica.expire_leases(100).expect("expire leases at tick 100");
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0].receipt.trigger, ContinuityRetractionTrigger::LeaseExpiry);
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 0);
    assert_eq!(replica.admit_assertion(&ws, 101).expect_err("expired lease denies").reason_code, "lease-expired");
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

    // Live ordered delivery across two connected peers.
    let mut live_a = setup_replica();
    let mut live_b = setup_replica();
    for (tick, ev) in [(10, &ev_clip), (12, &ev_ws), (20, &ev_disc)] {
        live_a.apply_replicated_event(ev, tick).expect("live_a");
        live_b.apply_replicated_event(ev, tick).expect("live_b");
    }
    assert_eq!(live_a.state_hash(), live_b.state_hash());

    // Simulated partitioned peer receives disconnect BEFORE delayed stale clip frame arrives.
    let mut sim_partitioned = setup_replica();
    sim_partitioned.apply_replicated_event(&ev_ws, 12).expect("sim ws");
    sim_partitioned.apply_replicated_event(&ev_disc, 20).expect("sim disconnect");
    let delayed_err = sim_partitioned
        .apply_replicated_event(&ev_clip, 25)
        .expect_err("delayed stale clip after partition must be rejected");
    assert_eq!(delayed_err.reason_code, "stale-generation");

    // Live and simulated partitioned replicas converge to byte-identical state hashes!
    assert_eq!(sim_partitioned.state_hash(), live_a.state_hash());
    assert_eq!(sim_partitioned.active_assertion_count(NS_PERSONAL), 1);
}
