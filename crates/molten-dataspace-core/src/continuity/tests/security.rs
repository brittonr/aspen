use super::*;

fn verify_rogue_retraction_denied(replica: &mut ContinuityReplica) {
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
}

fn verify_fence_jump_bounds(replica: &mut ContinuityReplica, before_hash: &str) {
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
}

fn verify_perpetual_and_overflow_grants(replica: &mut ContinuityReplica) {
    let perpetual = ContinuityPeerGrant::standard("evil-node", "sess-evil", NS_PERSONAL, "cap-evil", u64::MAX);
    assert!(matches!(replica.admit_peer_grant(perpetual, 20), Err(ContinuityError::InvalidGrantTtl { .. })));

    let mut cap_replica = ContinuityReplica::new();
    cap_replica
        .admit_namespace(ContinuityNamespaceDescriptor::standard(StandardNamespaceInput {
            namespace_id: NS_PERSONAL,
            owning_extension: "onix-mesh-ext",
            active_generation: 1,
            capability_scope: "cap.scope",
            max_lease_ttl_ticks: 600,
        }))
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
    assert_eq!(cap_replica.admit_peer_grant(overflow, 10), Err(ContinuityError::CapacityExceeded("grants")));
}

// r[verify molten.remote_dataspace.continuity_namespaces]
// r[verify molten.remote_dataspace.lease_bound_convergent_retraction]
#[test]
fn spoofed_origin_unauthenticated_retraction_u64_max_fence_and_perpetual_grants_are_denied() {
    let mut replica = setup_replica();
    let victim_env = peer_envelope(
        NS_PERSONAL,
        ("rats-terminal", "sess-rats", "cap-rats"),
        (1, 1, 400),
        packed_record(PackedRecordSpec {
            label: "WorkspaceContinuityAssertion",
            payload: "victim-ws",
        }),
    );

    let spoof_err = replica
        .admit_assertion("tile-desktop", &victim_env, 10)
        .expect_err("relaying peer spoofing another origin must deny");
    assert_eq!(spoof_err.reason_code, "spoofed-origin-sender");
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 0);

    replica.admit_assertion("rats-terminal", &victim_env, 10).expect("victim admits");
    let before_hash = replica.state_hash();

    verify_rogue_retraction_denied(&mut replica);
    verify_fence_jump_bounds(&mut replica, &before_hash);
    verify_perpetual_and_overflow_grants(&mut replica);
}
