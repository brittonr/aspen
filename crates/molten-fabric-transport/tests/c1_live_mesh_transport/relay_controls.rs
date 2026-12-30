//! Distinct-process `molten-iroh-mesh-relay-v1` IP-rebind reconnection, per-scope encrypted
//! `SignedAddressHint` confidentiality, revoked old-key denial, 0-RTT denial, and `direct-lan`
//! relay/discovery refusal controls.

// r[verify molten.fabric_transport.mesh_relay_and_signed_hints]

use super::support::*;
use super::worker::*;

fn relay_descriptor() -> TestResult<molten_fabric_transport::MeshRelayProfileDescriptor> {
    let re = |e: molten_fabric_transport::MeshRelayIssue| e.code().to_owned();
    Ok(molten_fabric_transport::MeshRelayProfileDescriptor {
        profile_id: molten_fabric_transport::MESH_RELAY_PROFILE_ID.to_owned(),
        relay_mode: molten_fabric_transport::RelayModeSelection::OperatorAllowlistOnly,
        discovery_mode: molten_fabric_transport::DiscoveryModeSelection::PerScopeEncryptedSignedHintsOnly,
        secondary_plaintext_policy: molten_fabric_transport::SecondaryPlaintextChannelPolicy::Prohibited,
        zero_rtt_policy: molten_fabric_transport::ZeroRttPolicy::Denied,
        max_clock_skew_ms: molten_fabric_transport::HintClockSkewMs::new(5_000).map_err(re)?,
        max_hint_ttl_ms: molten_fabric_transport::HintTtlMs::new(60_000).map_err(re)?,
        max_addrs_per_hint: molten_fabric_transport::HintAddrLimit::new(4).map_err(re)?,
    })
}

fn operator_allowlist()
-> TestResult<(molten_fabric_transport::OperatorRelayAllowlist, molten_fabric_transport::OperatorRelayUrl)> {
    let re = |e: molten_fabric_transport::MeshRelayIssue| e.code().to_owned();
    let url = molten_fabric_transport::OperatorRelayUrl::parse("https://relay.operator.internal:8443").map_err(re)?;
    let list = molten_fabric_transport::OperatorRelayAllowlist::new(&blake3_tag("op-auth"), &[
        molten_fabric_transport::RelayAllowlistEntry {
            url: url.clone(),
            relay_identity_ref: blake3_tag("op-relay-1"),
        },
    ])
    .map_err(re)?;
    Ok((list, url))
}

fn build_lookup(
    reader: &str,
    scope: &str,
    allow_loopback: bool,
) -> TestResult<molten_fabric_transport::mesh_shell::EncryptedSignedHintLookup> {
    let re = |e: molten_fabric_transport::MeshRelayIssue| e.code().to_owned();
    let (allowlist, _) = operator_allowlist()?;
    molten_fabric_transport::mesh_shell::EncryptedSignedHintLookup::new(
        molten_fabric_transport::mesh_shell::HintResolverConfig {
            profile: relay_descriptor()?,
            allowlist,
            address_policy: molten_fabric_transport::AddressClassPolicy {
                loopback: if allow_loopback {
                    molten_fabric_transport::LoopbackAddressPolicy::ExplicitLocalTestOnly
                } else {
                    molten_fabric_transport::LoopbackAddressPolicy::Prohibited
                },
            },
            cluster_id: molten_fabric_transport::ClusterId::new("cluster-aspen").map_err(re)?,
            recipient_scope: molten_fabric_transport::RecipientScopeId::new(scope).map_err(re)?,
            reader_member_id: molten_fabric_transport::MemberId::new(reader).map_err(re)?,
            initial_epoch: molten_fabric_transport::MembershipEpoch::new(1).map_err(re)?,
        },
    )
    .map_err(|e| e.to_string())
}

fn provision_and_rotate(
    lookup: &molten_fabric_transport::mesh_shell::EncryptedSignedHintLookup,
    old_key: &molten_fabric_transport::mesh_shell::ScopeSecretKey,
    rotated_key: &molten_fabric_transport::mesh_shell::ScopeSecretKey,
) -> TestResult<()> {
    let re = |e: molten_fabric_transport::MeshRelayIssue| e.code().to_owned();
    let mut r1 = std::collections::BTreeSet::new();
    r1.insert(molten_fabric_transport::MemberId::new("member-east").map_err(re)?);
    r1.insert(molten_fabric_transport::MemberId::new("member-revoked").map_err(re)?);
    lookup
        .provision_scope_key(
            molten_fabric_transport::ScopeKeyDescriptor {
                key_id: old_key.key_id().clone(),
                cluster_id: molten_fabric_transport::ClusterId::new("cluster-aspen").map_err(re)?,
                scope_id: molten_fabric_transport::RecipientScopeId::new("scope-east").map_err(re)?,
                membership_epoch: molten_fabric_transport::MembershipEpoch::new(1).map_err(re)?,
                key_generation: molten_fabric_transport::ScopeKeyGeneration::new(1).map_err(re)?,
                provisioning_source: molten_fabric_transport::KeyProvisioningSource::ClusterCaBootstrap {
                    authority_ref: blake3_tag("cluster-ca"),
                },
                authorized_recipients: r1,
            },
            Some(old_key.clone()),
        )
        .map_err(|e| e.to_string())?;
    let mut r2 = std::collections::BTreeSet::new();
    r2.insert(molten_fabric_transport::MemberId::new("member-east").map_err(re)?);
    let mut revoked = std::collections::BTreeSet::new();
    revoked.insert(molten_fabric_transport::MemberId::new("member-revoked").map_err(re)?);
    lookup
        .rotate_scope_key(
            molten_fabric_transport::ScopeKeyRotationRequest {
                scope_id: molten_fabric_transport::RecipientScopeId::new("scope-east").map_err(re)?,
                next_key_id: rotated_key.key_id().clone(),
                next_membership_epoch: molten_fabric_transport::MembershipEpoch::new(2).map_err(re)?,
                next_key_generation: molten_fabric_transport::ScopeKeyGeneration::new(2).map_err(re)?,
                provisioning_source: molten_fabric_transport::KeyProvisioningSource::ClusterCaBootstrap {
                    authority_ref: blake3_tag("cluster-ca-rot"),
                },
                next_authorized_recipients: r2,
                newly_revoked_members: revoked,
            },
            Some(rotated_key.clone()),
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_mesh_relay_ip_rebind_and_scope_confidentiality_controls() -> TestResult<()> {
    let dir = TempDirGuard::new(&std::env::temp_dir(), "c1-relay-rebind")?;
    let re = |e: molten_fabric_transport::MeshRelayIssue| e.code().to_owned();
    let pe = |e: molten_fabric_transport::MeshPoolIssue| e.code().to_owned();
    let old_key =
        molten_fabric_transport::mesh_shell::ScopeSecretKey::from_bytes([0x41u8; 32]).map_err(|e| e.to_string())?;
    let rotated_key =
        molten_fabric_transport::mesh_shell::ScopeSecretKey::from_bytes([0x42u8; 32]).map_err(|e| e.to_string())?;
    let west_key =
        molten_fabric_transport::mesh_shell::ScopeSecretKey::from_bytes([0x43u8; 32]).map_err(|e| e.to_string())?;

    let lookup_east = build_lookup("member-east", "scope-east", true)?;
    provision_and_rotate(&lookup_east, &old_key, &rotated_key)?;
    let lookup_west = build_lookup("member-west", "scope-west", false)?;
    let (allowlist, relay_url) = operator_allowlist()?;

    // Direct-LAN strict refusal of AddressLookup & public default relays.
    let direct_with_lookup = molten_fabric_transport::mesh_shell::IrohPeerMesh::bind(
        loopback_zero(),
        make_capability(0x50, "direct-refuse")?,
        direct_lan_config(65_536, 4, 8, 1, 2_000)?,
        Some(lookup_east.clone()),
    )
    .await;
    assert_eq!(
        direct_with_lookup.expect_err("direct-lan must refuse lookup"),
        molten_fabric_transport::mesh_shell::FrameError::Relay(
            molten_fabric_transport::MeshRelayIssue::DirectLanForbidsRelayOrDiscovery
        )
    );
    assert_eq!(
        molten_fabric_transport::OperatorRelayUrl::parse("https://use1-1.relay.iroh.network"),
        Err(molten_fabric_transport::MeshRelayIssue::PublicDefaultRelayProhibited)
    );

    // Distinct server child process 1 (initial socket) -> client resolves via sealed hint at epoch 2.
    let srv_seed = 0x51u8;
    let cli_seed = 0x52u8;
    let srv1 = spawn_child_server(
        dir.path(),
        default_child_cfg(dir.path(), srv_seed, "relay-srv-1", vec![cli_seed], ChildFaultSpec::Normal),
    )
    .await?;
    let cli_cfg = molten_fabric_transport::mesh_shell::PeerPoolConfig {
        profile_mode: molten_fabric_transport::mesh_shell::ProfileMode::RelayOptIn {
            descriptor: relay_descriptor()?,
            allowlist,
            relay_urls: vec![relay_url.clone()],
        },
        ..direct_lan_config(65_536, 4, 16, 1, 3_000)?
    };
    let cli = molten_fabric_transport::mesh_shell::IrohPeerMesh::bind(
        loopback_zero(),
        make_capability(cli_seed, "relay-cli")?,
        cli_cfg,
        Some(lookup_east.clone()),
    )
    .await
    .map_err(|e| e.to_string())?;
    cli.admit_peer(admit_entry(srv1.endpoint_id, "relay-srv")).map_err(|e| e.to_string())?;

    let signer = make_secret_key(srv_seed);
    let hint1 = molten_fabric_transport::SignedAddressHint {
        profile_id: molten_fabric_transport::MESH_RELAY_PROFILE_ID.to_owned(),
        cluster_id: molten_fabric_transport::ClusterId::new("cluster-aspen").map_err(re)?,
        member_id: molten_fabric_transport::MemberId::new("member-srv").map_err(re)?,
        membership_epoch: molten_fabric_transport::MembershipEpoch::new(2).map_err(re)?,
        generation: molten_fabric_transport::MeshGeneration::new(1).map_err(pe)?,
        allowed_recipient_scope: molten_fabric_transport::RecipientScopeId::new("scope-east").map_err(re)?,
        bounded_addrs: vec![
            molten_fabric_transport::HintAddress::DirectSocket(srv1.ready.socket_addr),
            molten_fabric_transport::HintAddress::AllowlistedRelay(relay_url.clone()),
        ],
        issued_at_ms: molten_fabric_transport::TimestampMs::new(10_000),
        expires_at_ms: molten_fabric_transport::TimestampMs::new(60_000),
        signer_endpoint_id: molten_fabric_transport::MeshEndpointId::new(&format!("iroh:{}", signer.public()))
            .map_err(pe)?,
    };
    let sealed1 = molten_fabric_transport::mesh_shell::seal_signed_hint(&signer, &rotated_key, &hint1, [0x5Au8; 24])
        .map_err(|e| e.to_string())?;
    assert!(!sealed1.ciphertext.windows(relay_url.as_str().len()).any(|w| w == relay_url.as_str().as_bytes()));
    assert_eq!(
        lookup_west.try_decrypt_with_held_key(&sealed1, &west_key),
        Err(molten_fabric_transport::mesh_shell::FrameError::DecryptionFailed)
    );
    assert_eq!(
        lookup_east.try_decrypt_with_held_key(&sealed1, &old_key),
        Err(molten_fabric_transport::mesh_shell::FrameError::DecryptionFailed)
    );

    // Stale epoch (epoch 1 < active epoch 2) denied fail-closed.
    let mut stale_hint = hint1.clone();
    stale_hint.membership_epoch = molten_fabric_transport::MembershipEpoch::new(1).map_err(re)?;
    let sealed_stale =
        molten_fabric_transport::mesh_shell::seal_signed_hint(&signer, &rotated_key, &stale_hint, [0x5Bu8; 24])
            .map_err(|e| e.to_string())?;
    let stale_epoch_res = lookup_east.ingest_sealed_hint(
        &sealed_stale,
        molten_fabric_transport::TimestampMs::new(12_000),
        molten_fabric_transport::MeshGeneration::new(1).map_err(pe)?,
    );
    assert_eq!(
        stale_epoch_res,
        Err(molten_fabric_transport::mesh_shell::FrameError::Relay(
            molten_fabric_transport::MeshRelayIssue::StaleMembershipEpoch {
                current: 2,
                observed: 1,
            }
        ))
    );

    // Prohibited loopback address denied fail-closed under `LoopbackAddressPolicy::Prohibited`.
    let lookup_strict_addr = build_lookup("member-east", "scope-east", false)?;
    provision_and_rotate(&lookup_strict_addr, &old_key, &rotated_key)?;
    let prohibited_addr_err = lookup_strict_addr.ingest_sealed_hint(
        &sealed1,
        molten_fabric_transport::TimestampMs::new(12_000),
        molten_fabric_transport::MeshGeneration::new(1).map_err(pe)?,
    );
    assert_eq!(
        prohibited_addr_err,
        Err(molten_fabric_transport::mesh_shell::FrameError::Relay(
            molten_fabric_transport::MeshRelayIssue::ProhibitedAddress
        ))
    );

    let _ = lookup_east
        .ingest_sealed_hint(
            &sealed1,
            molten_fabric_transport::TimestampMs::new(12_000),
            molten_fabric_transport::MeshGeneration::new(1).map_err(pe)?,
        )
        .map_err(|e| e.to_string())?;
    let r1 = cli
        .send_request(
            &molten_fabric_transport::mesh_shell::PeerTargetAddr::ResolveById(srv1.endpoint_id),
            molten_fabric_transport::MeshFrameSequence::new(1),
            b"hint-1",
            molten_fabric_transport::MeshTickMs::new(12_000),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(r1.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);

    // 0-RTT early data denied fail-closed on active connection.
    let conn = cli.cached_connection_for(srv1.endpoint_id).await.ok_or_else(|| "missing cached conn".to_owned())?;
    assert_eq!(
        lookup_east.verify_peer_operation(&conn, &molten_fabric_transport::mesh_shell::PeerOperationCheck {
            expected_endpoint: srv1.endpoint_id,
            is_zero_rtt: true,
            peer_member_id: molten_fabric_transport::MemberId::new("member-srv").map_err(re)?,
            peer_identity: make_authority("relay-srv"),
        }),
        Err(molten_fabric_transport::mesh_shell::FrameError::Relay(
            molten_fabric_transport::MeshRelayIssue::ZeroRttEarlyDataDenied
        ))
    );

    // Rebind server to new distinct OS process & socket at generation 2, ingest updated hint,
    // reconnect!
    let _ = srv1.stop_and_collect_stats().await?;
    let mut cfg2 = default_child_cfg(dir.path(), srv_seed, "relay-srv-2", vec![cli_seed], ChildFaultSpec::Normal);
    cfg2.initial_generation = 2;
    let srv2 = spawn_child_server(dir.path(), cfg2).await?;
    let gen2 = molten_fabric_transport::MeshGeneration::new(2).map_err(pe)?;
    let _ = cli.rotate_generation(gen2).await.map_err(|e| e.to_string())?;
    let mut hint2 = hint1;
    hint2.generation = gen2;
    hint2.bounded_addrs = vec![molten_fabric_transport::HintAddress::DirectSocket(
        srv2.ready.socket_addr,
    )];
    let sealed2 = molten_fabric_transport::mesh_shell::seal_signed_hint(&signer, &rotated_key, &hint2, [0x5Cu8; 24])
        .map_err(|e| e.to_string())?;
    let _ = lookup_east
        .ingest_sealed_hint(&sealed2, molten_fabric_transport::TimestampMs::new(15_000), gen2)
        .map_err(|e| e.to_string())?;
    let r2 = cli
        .send_request(
            &molten_fabric_transport::mesh_shell::PeerTargetAddr::ResolveById(srv2.endpoint_id),
            molten_fabric_transport::MeshFrameSequence::new(2),
            b"hint-2-rebind",
            molten_fabric_transport::MeshTickMs::new(15_000),
        )
        .await
        .map_err(|e| e.to_string())?;
    assert_eq!(r2.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);
    assert_eq!(r2.generation.get(), 2);

    cli.close().await;
    let stats2 = srv2.stop_and_collect_stats().await?;
    assert_eq!(stats2.frames_acked, 1);

    let receipt = LiveTestReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "distinct_process_mesh_relay_ip_rebind_and_scope_confidentiality",
        initial_state: serde_json::json!({"profile": molten_fabric_transport::MESH_RELAY_PROFILE_ID, "epoch": 2}),
        planted_fault: "out_of_scope_decrypt + revoked_old_key_decrypt + stale_epoch + zero_rtt + direct_lan_relay + ip_rebind",
        observed_outcome: serde_json::json!({
            "initial_hint_delivered": r1.verdict.outcome == molten_fabric_transport::DeliveryOutcome::Delivered,
            "rebind_hint_delivered": r2.verdict.outcome == molten_fabric_transport::DeliveryOutcome::Delivered,
            "rebind_frames_acked": stats2.frames_acked,
        }),
        pass_predicate: "initial_hint_delivered && rebind_hint_delivered && zero_leakage && all_negatives_denied",
        passed: stats2.frames_acked == 1 && r2.verdict.outcome == molten_fabric_transport::DeliveryOutcome::Delivered,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    Ok(())
}
