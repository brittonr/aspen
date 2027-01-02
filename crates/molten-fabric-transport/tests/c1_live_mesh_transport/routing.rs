//! Distinct-process `molten-iroh-mesh-relay-v1` IP-rebind reconnection, per-scope encrypted
//! `SignedAddressHint` confidentiality, revoked old-key denial, 0-RTT denial, and `direct-lan`
//! relay/discovery refusal controls.

// r[verify molten.fabric_transport.mesh_relay_and_signed_hints]

mod setup;

use self::setup::*;
use super::support::*;
use super::worker::*;

struct ScopeKeySet {
    old_key: molten_fabric_transport::mesh_shell::ScopeSecretKey,
    rotated_key: molten_fabric_transport::mesh_shell::ScopeSecretKey,
    west_key: molten_fabric_transport::mesh_shell::ScopeSecretKey,
}

async fn verify_direct_lan_refusals(
    lookup_east: &molten_fabric_transport::mesh_shell::EncryptedSignedHintLookup,
) -> TestResult<()> {
    let direct_with_lookup = molten_fabric_transport::mesh_shell::IrohPeerMesh::bind(
        loopback_zero(),
        make_capability(0x50, "direct-refuse")?,
        direct_lan_config(DirectLanSpec {
            max_per_peer_ops: 8,
            io_timeout_ms: 2_000,
            ..DirectLanSpec::STANDARD
        })?,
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
    Ok(())
}

fn verify_sealed_hint_denials(
    lookup_east: &molten_fabric_transport::mesh_shell::EncryptedSignedHintLookup,
    keys: &ScopeKeySet,
    signer: &iroh::SecretKey,
    hint1: &molten_fabric_transport::SignedAddressHint,
) -> TestResult<molten_fabric_transport::mesh_shell::SealedAddressHint> {
    let re = |e: molten_fabric_transport::MeshRelayIssue| e.code().to_owned();
    let pe = |e: molten_fabric_transport::MeshPoolIssue| e.code().to_owned();
    let lookup_west = build_lookup(LookupSpec {
        reader: "member-west",
        scope: "scope-west",
        is_loopback_allowed: false,
    })?;
    let (_, relay_url) = operator_allowlist()?;

    let sealed1 = molten_fabric_transport::mesh_shell::seal_signed_hint(signer, &keys.rotated_key, hint1, [0x5Au8; 24])
        .map_err(|e| e.to_string())?;
    assert!(!sealed1.ciphertext.windows(relay_url.as_str().len()).any(|w| w == relay_url.as_str().as_bytes()));
    assert_eq!(
        lookup_west.try_decrypt_with_held_key(&sealed1, &keys.west_key),
        Err(molten_fabric_transport::mesh_shell::FrameError::DecryptionFailed)
    );
    assert_eq!(
        lookup_east.try_decrypt_with_held_key(&sealed1, &keys.old_key),
        Err(molten_fabric_transport::mesh_shell::FrameError::DecryptionFailed)
    );

    let mut stale_hint = hint1.clone();
    stale_hint.membership_epoch = molten_fabric_transport::MembershipEpoch::new(1).map_err(re)?;
    let sealed_stale =
        molten_fabric_transport::mesh_shell::seal_signed_hint(signer, &keys.rotated_key, &stale_hint, [0x5Bu8; 24])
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

    let lookup_strict_addr = build_lookup(LookupSpec {
        reader: "member-east",
        scope: "scope-east",
        is_loopback_allowed: false,
    })?;
    provision_and_rotate(&lookup_strict_addr, &keys.old_key, &keys.rotated_key)?;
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
    Ok(sealed1)
}

async fn verify_zero_rtt_denial_and_rebind(
    dir: &std::path::Path,
    cli: &molten_fabric_transport::mesh_shell::IrohPeerMesh,
    lookup_east: &molten_fabric_transport::mesh_shell::EncryptedSignedHintLookup,
    rebind_ctx: (
        SpawnedChildServer,
        &iroh::SecretKey,
        &molten_fabric_transport::mesh_shell::ScopeSecretKey,
        molten_fabric_transport::SignedAddressHint,
    ),
) -> TestResult<(bool, u64)> {
    let re = |e: molten_fabric_transport::MeshRelayIssue| e.code().to_owned();
    let pe = |e: molten_fabric_transport::MeshPoolIssue| e.code().to_owned();
    let (srv1, signer, rotated_key, mut hint2) = rebind_ctx;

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

    let _ = srv1.stop_and_collect_stats().await?;
    let mut cfg2 = default_child_cfg(dir, 0x51u8, "relay-srv-2", vec![0x52u8], ChildFaultSpec::Normal);
    cfg2.initial_generation = 2;
    let srv2 = spawn_child_server(dir, cfg2).await?;
    let gen2 = molten_fabric_transport::MeshGeneration::new(2).map_err(pe)?;
    let _ = cli.rotate_generation(gen2).await.map_err(|e| e.to_string())?;
    hint2.generation = gen2;
    hint2.bounded_addrs = vec![molten_fabric_transport::HintAddress::DirectSocket(
        srv2.ready.socket_addr,
    )];
    let sealed2 = molten_fabric_transport::mesh_shell::seal_signed_hint(signer, rotated_key, &hint2, [0x5Cu8; 24])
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

    let stats2 = srv2.stop_and_collect_stats().await?;
    assert_eq!(stats2.frames_acked, 1);
    Ok((r2.verdict.outcome == molten_fabric_transport::DeliveryOutcome::Delivered, stats2.frames_acked))
}

fn build_initial_hint(
    signer: &iroh::SecretKey,
    socket_addr: std::net::SocketAddr,
    relay_url: molten_fabric_transport::OperatorRelayUrl,
) -> TestResult<molten_fabric_transport::SignedAddressHint> {
    let re = |e: molten_fabric_transport::MeshRelayIssue| e.code().to_owned();
    let pe = |e: molten_fabric_transport::MeshPoolIssue| e.code().to_owned();
    let hint = molten_fabric_transport::SignedAddressHint {
        profile_id: molten_fabric_transport::MESH_RELAY_PROFILE_ID.to_owned(),
        cluster_id: molten_fabric_transport::ClusterId::new("cluster-aspen").map_err(re)?,
        member_id: molten_fabric_transport::MemberId::new("member-srv").map_err(re)?,
        membership_epoch: molten_fabric_transport::MembershipEpoch::new(2).map_err(re)?,
        generation: molten_fabric_transport::MeshGeneration::new(1).map_err(pe)?,
        allowed_recipient_scope: molten_fabric_transport::RecipientScopeId::new("scope-east").map_err(re)?,
        bounded_addrs: vec![
            molten_fabric_transport::HintAddress::DirectSocket(socket_addr),
            molten_fabric_transport::HintAddress::AllowlistedRelay(relay_url),
        ],
        issued_at_ms: molten_fabric_transport::TimestampMs::new(10_000),
        expires_at_ms: molten_fabric_transport::TimestampMs::new(60_000),
        signer_endpoint_id: molten_fabric_transport::MeshEndpointId::new(&format!("iroh:{}", signer.public()))
            .map_err(pe)?,
    };
    debug_assert_eq!(hint.bounded_addrs.len(), 2);
    debug_assert_eq!(hint.profile_id, molten_fabric_transport::MESH_RELAY_PROFILE_ID);
    Ok(hint)
}

async fn bind_relay_client(
    lookup_east: &molten_fabric_transport::mesh_shell::EncryptedSignedHintLookup,
    allowlist: molten_fabric_transport::OperatorRelayAllowlist,
    relay_url: molten_fabric_transport::OperatorRelayUrl,
    server_id: iroh::EndpointId,
) -> TestResult<molten_fabric_transport::mesh_shell::IrohPeerMesh> {
    let cli_cfg = molten_fabric_transport::mesh_shell::PeerHubConfig {
        profile_mode: molten_fabric_transport::mesh_shell::ProfileMode::RelayOptIn {
            descriptor: relay_descriptor()?,
            allowlist,
            relay_urls: vec![relay_url],
        },
        ..direct_lan_config(DirectLanSpec {
            max_per_peer_ops: 16,
            ..DirectLanSpec::STANDARD
        })?
    };
    let cli = molten_fabric_transport::mesh_shell::IrohPeerMesh::bind(
        loopback_zero(),
        make_capability(0x52u8, "relay-cli")?,
        cli_cfg,
        Some(lookup_east.clone()),
    )
    .await
    .map_err(|e| e.to_string())?;
    cli.admit_peer(admit_entry(server_id, "relay-srv")).map_err(|e| e.to_string())?;
    debug_assert_ne!(cli.local_endpoint_id(), server_id);
    debug_assert_ne!(cli.local_addr().port(), 0);
    Ok(cli)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_process_mesh_relay_ip_rebind_and_scope_confidentiality_controls() -> TestResult<()> {
    let dir = TempDirGuard::new(&std::env::temp_dir(), "c1-relay-rebind")?;
    let pe = |e: molten_fabric_transport::MeshPoolIssue| e.code().to_owned();
    let keys = ScopeKeySet {
        old_key: molten_fabric_transport::mesh_shell::ScopeSecretKey::from_bytes([0x41u8; 32])
            .map_err(|e| e.to_string())?,
        rotated_key: molten_fabric_transport::mesh_shell::ScopeSecretKey::from_bytes([0x42u8; 32])
            .map_err(|e| e.to_string())?,
        west_key: molten_fabric_transport::mesh_shell::ScopeSecretKey::from_bytes([0x43u8; 32])
            .map_err(|e| e.to_string())?,
    };

    let lookup_east = build_lookup(LookupSpec {
        reader: "member-east",
        scope: "scope-east",
        is_loopback_allowed: true,
    })?;
    provision_and_rotate(&lookup_east, &keys.old_key, &keys.rotated_key)?;
    verify_direct_lan_refusals(&lookup_east).await?;
    let (allowlist, relay_url) = operator_allowlist()?;
    let srv1 = spawn_child_server(
        dir.path(),
        default_child_cfg(dir.path(), 0x51u8, "relay-srv-1", vec![0x52u8], ChildFaultSpec::Normal),
    )
    .await?;
    let cli = bind_relay_client(&lookup_east, allowlist, relay_url.clone(), srv1.endpoint_id).await?;
    let signer = make_secret_key(0x51u8);
    let hint1 = build_initial_hint(&signer, srv1.ready.socket_addr, relay_url)?;
    let sealed1 = verify_sealed_hint_denials(&lookup_east, &keys, &signer, &hint1)?;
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
    let (rebind_delivered, rebind_frames_acked) =
        verify_zero_rtt_denial_and_rebind(dir.path(), &cli, &lookup_east, (srv1, &signer, &keys.rotated_key, hint1))
            .await?;
    cli.close().await;
    let receipt = LiveTestReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "distinct_process_mesh_relay_ip_rebind_and_scope_confidentiality",
        initial_state: serde_json::json!({"profile": molten_fabric_transport::MESH_RELAY_PROFILE_ID, "epoch": 2}),
        planted_fault: "out_of_scope_decrypt + revoked_old_key_decrypt + stale_epoch + zero_rtt + direct_lan_relay + ip_rebind",
        observed_outcome: serde_json::json!({
            "initial_hint_delivered": r1.verdict.outcome == molten_fabric_transport::DeliveryOutcome::Delivered,
            "rebind_hint_delivered": rebind_delivered,
            "rebind_frames_acked": rebind_frames_acked,
        }),
        pass_predicate: "initial_hint_delivered && rebind_hint_delivered && zero_leakage && all_negatives_denied",
        passed: rebind_frames_acked == 1 && rebind_delivered,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    Ok(())
}
