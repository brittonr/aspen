// r[verify molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;

#[test]
fn out_of_scope_member_and_revoked_old_key_holder_fail_decryption_without_leakage() {
    let secret_ip = std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::new(10, 42, 77, 19)), 41_443);
    let signer_secret = make_secret_key(0x91);
    let old_key = ScopeSecretKey::from_bytes([0x11u8; 32]).expect("old key");
    let rotated_key = ScopeSecretKey::from_bytes([0x22u8; 32]).expect("rotated key");
    let other_scope_key = ScopeSecretKey::from_bytes([0x33u8; 32]).expect("other key");

    let (lookup_east, relay_url) = provision_and_rotate_east(&old_key, &rotated_key);
    let (lookup_west, _) = relay::make_resolver(relay::ResolverSpec {
        reader: "member-west-admitted",
        scope: "scope-west",
        epoch: 1,
        is_loopback_allowed: false,
    });

    let hint = SignedAddressHint {
        profile_id: MESH_RELAY_PROFILE_ID.to_owned(),
        cluster_id: ClusterId::new("cluster-aspen").expect("cluster"),
        member_id: MemberId::new("member-publisher").expect("pub"),
        membership_epoch: MembershipEpoch::new(2).expect("epoch 2"),
        generation: MeshGeneration::new(1).expect("gen 1"),
        allowed_recipient_scope: RecipientScopeId::new("scope-east").expect("scope"),
        bounded_addrs: vec![
            HintAddress::DirectSocket(secret_ip),
            HintAddress::AllowlistedRelay(relay_url.clone()),
        ],
        issued_at_ms: TimestampMs::new(20_000),
        expires_at_ms: TimestampMs::new(60_000),
        signer_endpoint_id: MeshEndpointId::new(&format!("iroh:{}", signer_secret.public())).expect("id"),
    };
    let sealed = seal_signed_hint(&signer_secret, &rotated_key, &hint, [0x7Au8; 24]).expect("seal hint");

    assert!(!sealed.ciphertext.windows(4).any(|w| w == [10, 42, 77, 19]));
    assert!(!sealed.ciphertext.windows(relay_url.as_str().len()).any(|w| w == relay_url.as_str().as_bytes()));

    let validated = lookup_east
        .ingest_sealed_hint(&sealed, TimestampMs::new(25_000), MeshGeneration::new(1).expect("gen 1"))
        .expect("authorized reader succeeds");
    assert_eq!(validated.locators.len(), 2);

    assert_eq!(lookup_west.try_decrypt_with_held_key(&sealed, &other_scope_key), Err(FrameError::DecryptionFailed));
    assert!(
        lookup_west
            .ingest_sealed_hint(&sealed, TimestampMs::new(25_000), MeshGeneration::new(1).expect("gen 1"))
            .is_err()
    );
    assert_eq!(lookup_east.try_decrypt_with_held_key(&sealed, &old_key), Err(FrameError::DecryptionFailed));
}

#[tokio::test]
async fn direct_lan_refuses_relays_and_lookup_and_public_relays_fail_closed() {
    let (lookup, _) = relay::make_resolver(relay::ResolverSpec {
        reader: "member-a",
        scope: "scope-a",
        epoch: 1,
        is_loopback_allowed: true,
    });
    let direct_with_lookup = IrohPeerMesh::bind(
        loopback_zero(),
        make_capability(0xA1, "direct-no-lookup"),
        direct_lan_config(4, 1_000),
        Some(lookup),
    )
    .await;
    assert_eq!(
        direct_with_lookup.expect_err("direct-lan must refuse AddressLookup"),
        FrameError::Relay(MeshRelayIssue::DirectLanForbidsRelayOrDiscovery)
    );
    assert_eq!(
        OperatorRelayUrl::parse("https://use1-1.relay.iroh.network"),
        Err(MeshRelayIssue::PublicDefaultRelayProhibited)
    );

    let client =
        IrohPeerMesh::bind(loopback_zero(), make_capability(0xA2, "direct-no-relay"), direct_lan_config(4, 500), None)
            .await
            .expect("bind direct-lan client");
    let peer_id = make_secret_key(0xA3).public();
    client
        .admit_peer(PeerAdmission {
            endpoint_id: peer_id,
            authority: make_authority("direct-peer"),
        })
        .expect("admit peer");
    let relay_target = iroh::EndpointAddr::from_parts(peer_id, [iroh::TransportAddr::Relay(
        "https://relay.operator.internal:8443".parse().expect("relay url"),
    )]);
    let dial_res = client
        .send_request(
            &PeerTargetAddr::Explicit(relay_target),
            MeshFrameSequence::new(1),
            b"blocked-relay-dial",
            MeshTickMs::new(10),
        )
        .await;
    assert!(dial_res.is_err(), "direct-lan before_connect hook must refuse relay transport addresses");

    let _dns = build_hardened_dns_resolver();
    tokio::time::timeout(std::time::Duration::from_secs(2), client.close()).await.expect("close");
}

fn provision_and_rotate_east(
    old_key: &ScopeSecretKey,
    rotated_key: &ScopeSecretKey,
) -> (EncryptedSignedHintLookup, OperatorRelayUrl) {
    let (lookup_east, relay_url) = relay::make_resolver(relay::ResolverSpec {
        reader: "member-east",
        scope: "scope-east",
        epoch: 1,
        is_loopback_allowed: false,
    });
    let mut initial_recipients = std::collections::BTreeSet::new();
    initial_recipients.insert(MemberId::new("member-east").expect("m"));
    initial_recipients.insert(MemberId::new("member-revoked").expect("m"));
    lookup_east
        .provision_scope_key(
            ScopeKeyDescriptor {
                key_id: old_key.key_id().clone(),
                cluster_id: ClusterId::new("cluster-aspen").expect("cluster"),
                scope_id: RecipientScopeId::new("scope-east").expect("scope"),
                membership_epoch: MembershipEpoch::new(1).expect("epoch 1"),
                key_generation: ScopeKeyGeneration::new(1).expect("key gen 1"),
                provisioning_source: KeyProvisioningSource::ClusterCaBootstrap {
                    authority_ref: blake3_tag("cluster-ca"),
                },
                authorized_recipients: initial_recipients,
            },
            Some(old_key.clone()),
        )
        .expect("provision epoch 1 key");

    let mut next_recipients = std::collections::BTreeSet::new();
    next_recipients.insert(MemberId::new("member-east").expect("m"));
    let mut newly_revoked = std::collections::BTreeSet::new();
    newly_revoked.insert(MemberId::new("member-revoked").expect("m"));
    lookup_east
        .rotate_scope_key(
            ScopeKeyRotationRequest {
                scope_id: RecipientScopeId::new("scope-east").expect("scope"),
                next_key_id: rotated_key.key_id().clone(),
                next_membership_epoch: MembershipEpoch::new(2).expect("epoch 2"),
                next_key_generation: ScopeKeyGeneration::new(2).expect("key gen 2"),
                provisioning_source: KeyProvisioningSource::ClusterCaBootstrap {
                    authority_ref: blake3_tag("cluster-ca-rot"),
                },
                next_authorized_recipients: next_recipients,
                newly_revoked_members: newly_revoked,
            },
            Some(rotated_key.clone()),
        )
        .expect("rotate scope key");
    debug_assert_ne!(old_key.key_id(), rotated_key.key_id());
    debug_assert!(!relay_url.as_str().is_empty());
    (lookup_east, relay_url)
}
