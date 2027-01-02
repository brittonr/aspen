use super::*;

fn verify_disconnect_and_rotation(replica: &mut ContinuityReplica) {
    let tile = ("tile-desktop", "sess-tile", "cap-tile");
    let clip = peer_envelope(
        NS_PERSONAL,
        tile,
        (1, 1, 400),
        packed_record(PackedRecordSpec {
            label: "ClipboardAssertion",
            payload: "clip-1",
        }),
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

    let clip_g2 = peer_envelope(
        NS_PERSONAL,
        tile,
        (2, 2, 400),
        packed_record(PackedRecordSpec {
            label: "ClipboardAssertion",
            payload: "clip-g2",
        }),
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
    let clip_g3 = peer_envelope(
        NS_PERSONAL,
        tile,
        (3, 3, 400),
        packed_record(PackedRecordSpec {
            label: "ClipboardAssertion",
            payload: "clip-g3",
        }),
    );
    replica.admit_assertion("tile-desktop", &clip_g3, 37).expect("gen 3 admits");
}

fn verify_authority_loss_and_expiry(replica: &mut ContinuityReplica) {
    let tile = ("tile-desktop", "sess-tile", "cap-tile");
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
    let rev_retry = peer_envelope(
        NS_PERSONAL,
        tile,
        (4, 4, 400),
        packed_record(PackedRecordSpec {
            label: "ClipboardAssertion",
            payload: "clip-g4",
        }),
    );
    assert_eq!(
        replica
            .admit_assertion("tile-desktop", &rev_retry, 41)
            .expect_err("revoked cap must deny")
            .reason_code,
        "capability-revoked"
    );

    let ws = peer_envelope(
        NS_PERSONAL,
        ("rats-terminal", "sess-rats", "cap-rats"),
        (1, 1, 100),
        packed_record(PackedRecordSpec {
            label: "WorkspaceContinuityAssertion",
            payload: "ws-1",
        }),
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

    verify_disconnect_and_rotation(&mut replica);
    verify_authority_loss_and_expiry(&mut replica);
}

// r[verify molten.remote_dataspace.lease_bound_convergent_retraction]
#[test]
fn revocation_at_denylist_capacity_prunes_stale_removes_grant_and_denies_reassert() {
    let mut replica = setup_replica();
    let rats = ("rats-terminal", "sess-rats", "cap-rats");
    let ws = peer_envelope(
        NS_PERSONAL,
        rats,
        (1, 1, 500),
        packed_record(PackedRecordSpec {
            label: "WorkspaceContinuityAssertion",
            payload: "live-ws",
        }),
    );
    replica.admit_assertion("rats-terminal", &ws, 10).expect("admit live ws");

    for idx in 0..MAX_CONTINUITY_REVOKED_CAPABILITIES {
        replica.insert_revoked_capability(format!("stale-cap-{idx}")).expect("fill denylist to capacity");
    }
    assert_eq!(replica.revoked_capabilities.len(), MAX_CONTINUITY_REVOKED_CAPABILITIES);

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

    let retry = peer_envelope(
        NS_PERSONAL,
        rats,
        (2, 2, 500),
        packed_record(PackedRecordSpec {
            label: "WorkspaceContinuityAssertion",
            payload: "resurrected-ws",
        }),
    );
    let err = replica
        .admit_assertion("rats-terminal", &retry, 25)
        .expect_err("re-assert after revocation must deny");
    assert_eq!(err.reason_code, "capability-revoked");
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 0);
}
