// r[verify molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;

pub(super) struct ResolverSpec<'a> {
    pub(super) reader: &'a str,
    pub(super) scope: &'a str,
    pub(super) epoch: u64,
    pub(super) is_loopback_allowed: bool,
}

pub(super) fn make_resolver(spec: ResolverSpec<'_>) -> (EncryptedSignedHintLookup, OperatorRelayUrl) {
    let (allowlist, relay_url) = make_operator_allowlist();
    let lookup = EncryptedSignedHintLookup::new(HintResolverConfig {
        profile: make_relay_descriptor(),
        allowlist,
        address_policy: AddressClassPolicy {
            loopback: if spec.is_loopback_allowed {
                LoopbackAddressPolicy::ExplicitLocalTestOnly
            } else {
                LoopbackAddressPolicy::Prohibited
            },
        },
        cluster_id: ClusterId::new("cluster-aspen").expect("cluster"),
        recipient_scope: RecipientScopeId::new(spec.scope).expect("scope"),
        reader_member_id: MemberId::new(spec.reader).expect("reader"),
        initial_epoch: MembershipEpoch::new(spec.epoch).expect("epoch"),
    })
    .expect("hint lookup");
    debug_assert!(!spec.reader.is_empty());
    debug_assert!(!spec.scope.is_empty());
    (lookup, relay_url)
}

#[tokio::test]
async fn encrypted_hint_resolves_live_endpoint_by_id_and_enforces_operation_authority() {
    let (reader_lookup, scope_key) = provisioned_east_resolver();
    let (allowlist, relay_url) = make_operator_allowlist();
    let server_secret = make_secret_key(0x81);
    let server = IrohPeerMesh::bind(loopback_zero(), make_capability(0x81, "srv"), direct_lan_config(4, 3_000), None)
        .await
        .expect("bind server");
    let client_cfg = PeerHubConfig {
        profile_mode: ProfileMode::RelayOptIn {
            descriptor: make_relay_descriptor(),
            allowlist,
            relay_urls: vec![relay_url],
        },
        ..direct_lan_config(4, 3_000)
    };
    let client =
        IrohPeerMesh::bind(loopback_zero(), make_capability(0x82, "cli"), client_cfg, Some(reader_lookup.clone()))
            .await
            .expect("bind client with EncryptedSignedHintLookup");
    admit_mutually(&server, &client);

    let sealed = reader_lookup
        .seal_current_endpoint_hint(server.endpoint(), &server_secret, &scope_key, &LocalHintSealRequest {
            publisher_member_id: MemberId::new("member-server").expect("srv"),
            generation: MeshGeneration::new(1).expect("gen 1"),
            nonce: [0x42u8; 24],
            issued_at_ms: TimestampMs::new(10_000),
            expires_at_ms: TimestampMs::new(50_000),
        })
        .expect("seal live hint");
    let validated = reader_lookup
        .ingest_sealed_hint(&sealed, TimestampMs::new(12_000), MeshGeneration::new(1).expect("gen 1"))
        .expect("ingest verified hint");
    assert!(!validated.authority_claim.is_authority_grant());

    let ingress = server.spawn_bounded_ingress(FaultMode::Normal);
    let receipt = client
        .send_request(
            &PeerTargetAddr::ResolveById(server.local_endpoint_id()),
            MeshFrameSequence::new(1),
            b"hint-resolved-frame",
            MeshTickMs::new(12_000),
        )
        .await
        .expect("dial resolved via EncryptedSignedHintLookup");
    assert_eq!(receipt.verdict.outcome, DeliveryOutcome::Delivered);

    assert_operation_checks(&reader_lookup, &client, server.local_endpoint_id()).await;
    ingress.shutdown().await;
    client.close().await;
    server.close().await;
}

fn provisioned_east_resolver() -> (EncryptedSignedHintLookup, ScopeSecretKey) {
    let (lookup, _) = make_resolver(ResolverSpec {
        reader: "member-client",
        scope: "scope-east",
        epoch: 1,
        is_loopback_allowed: true,
    });
    let scope_key = ScopeSecretKey::from_bytes([0xABu8; 32]).expect("scope key");
    let mut recipients = std::collections::BTreeSet::new();
    recipients.insert(MemberId::new("member-client").expect("m"));
    recipients.insert(MemberId::new("member-server").expect("m"));
    lookup
        .provision_scope_key(
            ScopeKeyDescriptor {
                key_id: scope_key.key_id().clone(),
                cluster_id: ClusterId::new("cluster-aspen").expect("cluster"),
                scope_id: RecipientScopeId::new("scope-east").expect("scope"),
                membership_epoch: MembershipEpoch::new(1).expect("epoch"),
                key_generation: ScopeKeyGeneration::new(1).expect("key gen"),
                provisioning_source: KeyProvisioningSource::OutOfBandOperatorBootstrap {
                    authority_ref: blake3_tag("operator-bootstrap"),
                },
                authorized_recipients: recipients,
            },
            Some(scope_key.clone()),
        )
        .expect("provision scope key");
    debug_assert!(scope_key.key_id().as_str().starts_with("blake3:"));
    debug_assert!(!scope_key.key_id().as_str().is_empty());
    (lookup, scope_key)
}

fn admit_mutually(server: &IrohPeerMesh, client: &IrohPeerMesh) {
    server
        .admit_peer(PeerAdmission {
            endpoint_id: client.local_endpoint_id(),
            authority: make_authority("hint-cli"),
        })
        .expect("admit client");
    client
        .admit_peer(PeerAdmission {
            endpoint_id: server.local_endpoint_id(),
            authority: make_authority("hint-srv"),
        })
        .expect("admit server");
}

async fn assert_operation_checks(
    lookup: &EncryptedSignedHintLookup,
    client: &IrohPeerMesh,
    server_id: iroh::EndpointId,
) {
    let conn = client.cached_connection_for(server_id).await.expect("cached connection");
    lookup
        .verify_peer_operation(&conn, &PeerOperationCheck {
            expected_endpoint: server_id,
            is_zero_rtt: false,
            peer_member_id: MemberId::new("member-server").expect("srv"),
            peer_identity: make_authority("hint-srv"),
        })
        .expect("valid operation authority passes");

    assert_eq!(
        lookup
            .verify_peer_operation(&conn, &PeerOperationCheck {
                expected_endpoint: server_id,
                is_zero_rtt: true,
                peer_member_id: MemberId::new("member-server").expect("srv"),
                peer_identity: make_authority("hint-srv"),
            })
            .expect_err("0-RTT must deny"),
        FrameError::Relay(MeshRelayIssue::ZeroRttEarlyDataDenied)
    );
    assert_eq!(
        lookup
            .verify_peer_operation(&conn, &PeerOperationCheck {
                expected_endpoint: server_id,
                is_zero_rtt: false,
                peer_member_id: MemberId::new("member-server").expect("srv"),
                peer_identity: PeerIdentityRefs {
                    transport_identity_ref: blake3_tag("t"),
                    membership_ref: None,
                    application_principal_ref: None,
                    trust_decision_ref: None,
                    capability_authority_ref: None,
                    bootstrap_policy_ref: None,
                },
            })
            .expect_err("missing UCAN authority must deny"),
        FrameError::Relay(MeshRelayIssue::MissingOperationAuthority)
    );
}
