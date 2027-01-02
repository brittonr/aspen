//! Unit tests for `molten-iroh-mesh-relay-v1` profiles, allowlists, and scope keys.

// r[verify molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod hints;
#[cfg(feature = "std")]
mod props;

const RELAY_AUTHORITY_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const RELAY_ID_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const SCOPE_KEY_A1: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
const SCOPE_KEY_A2: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
const SCOPE_KEY_B1: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
const CA_BOOTSTRAP_REF: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";

pub(super) fn profile_descriptor() -> MeshRelayProfileDescriptor {
    MeshRelayProfileDescriptor {
        profile_id: MESH_RELAY_PROFILE_ID.to_string(),
        relay_mode: RelayModeSelection::OperatorAllowlistOnly,
        discovery_mode: DiscoveryModeSelection::PerScopeEncryptedSignedHintsOnly,
        secondary_plaintext_policy: SecondaryPlaintextChannelPolicy::Prohibited,
        zero_rtt_policy: ZeroRttPolicy::Denied,
        max_clock_skew_ms: HintClockSkewMs::new(5_000).expect("skew"),
        max_hint_ttl_ms: HintTtlMs::new(60_000).expect("ttl"),
        max_addrs_per_hint: HintAddrLimit::new(4).expect("addrs"),
    }
}

pub(super) fn sample_allowlist() -> OperatorRelayAllowlist {
    let url = OperatorRelayUrl::parse("https://relay-a.cluster.internal:3340").expect("relay url");
    OperatorRelayAllowlist::new(RELAY_AUTHORITY_REF, &[RelayAllowlistEntry {
        url,
        relay_identity_ref: RELAY_ID_REF.to_string(),
    }])
    .expect("allowlist")
}

pub(super) fn sample_registry_and_context()
-> (ScopeKeyRegistry, HintValidationContext, SignedAddressHint, EncryptedHintEnvelope) {
    let cluster = ClusterId::new("cluster-prod-1").expect("cluster");
    let scope_a = RecipientScopeId::new("scope-raft-east").expect("scope a");
    let member_sender = MemberId::new("member-1").expect("sender");
    let member_reader = MemberId::new("member-2").expect("reader");
    let key_id = ScopeKeyId::new(SCOPE_KEY_A1).expect("key a1");
    let epoch = MembershipEpoch::new(3).expect("epoch 3");

    let mut recipients = alloc::collections::BTreeSet::new();
    recipients.insert(member_sender.clone());
    recipients.insert(member_reader.clone());

    let registry = provision_scope_key(&ScopeKeyRegistry::new(cluster.clone()), ScopeKeyDescriptor {
        key_id: key_id.clone(),
        cluster_id: cluster.clone(),
        scope_id: scope_a.clone(),
        membership_epoch: epoch,
        key_generation: ScopeKeyGeneration::new(1).expect("kgen 1"),
        provisioning_source: KeyProvisioningSource::ClusterCaBootstrap {
            authority_ref: CA_BOOTSTRAP_REF.to_string(),
        },
        authorized_recipients: recipients,
    })
    .expect("provision scope a");

    let context = HintValidationContext {
        profile: profile_descriptor(),
        allowlist: sample_allowlist(),
        address_policy: AddressClassPolicy::production_default(),
        expected_cluster_id: cluster.clone(),
        expected_recipient_scope: scope_a.clone(),
        reader_member_id: member_reader,
        current_membership_epoch: epoch,
        minimum_member_generation: MeshGeneration::new(2).expect("gen 2"),
        observed_now_ms: TimestampMs::new(100_000),
        revoked_members: alloc::collections::BTreeSet::new(),
    };

    let hint = sample_hint(cluster.clone(), scope_a.clone(), member_sender, epoch);
    let mut envelope = EncryptedHintEnvelope {
        profile_id: MESH_RELAY_PROFILE_ID.to_string(),
        cluster_id: cluster,
        allowed_recipient_scope: scope_a,
        scope_key_id: key_id,
        membership_epoch: epoch,
        nonce: [7_u8; HINT_NONCE_BYTES],
        ciphertext_blake3: AckDigest::from_payload(b"encrypted-hint-bytes"),
        ciphertext_len_bytes: 256,
        aad_digest: AckDigest::from_payload(b"placeholder"),
    };
    envelope.aad_digest = envelope_aad_digest(&envelope);
    debug_assert_eq!(envelope.aad_digest, envelope_aad_digest(&envelope));
    debug_assert!(registry.active_keys.contains_key(&context.expected_recipient_scope));
    (registry, context, hint, envelope)
}

fn sample_hint(
    cluster_id: ClusterId,
    allowed_recipient_scope: RecipientScopeId,
    member_id: MemberId,
    membership_epoch: MembershipEpoch,
) -> SignedAddressHint {
    SignedAddressHint {
        profile_id: MESH_RELAY_PROFILE_ID.to_string(),
        cluster_id,
        member_id,
        membership_epoch,
        generation: MeshGeneration::new(2).expect("gen 2"),
        allowed_recipient_scope,
        bounded_addrs: vec![
            HintAddress::DirectSocket(core::net::SocketAddr::new(
                core::net::IpAddr::V4(core::net::Ipv4Addr::new(10, 24, 0, 12)),
                4433,
            )),
            HintAddress::AllowlistedRelay(
                OperatorRelayUrl::parse("https://relay-a.cluster.internal:3340").expect("relay"),
            ),
        ],
        issued_at_ms: TimestampMs::new(95_000),
        expires_at_ms: TimestampMs::new(125_000),
        signer_endpoint_id: MeshEndpointId::new("iroh:member1key").expect("signer"),
    }
}

#[test]
fn direct_lan_remains_fail_closed_and_allowlist_denies_public_default_relays() {
    assert_eq!(
        validate_direct_lan_forbids_relay_and_discovery(
            DIRECT_LAN_STREAM_PROFILE,
            RelayModeSelection::DisabledFailClosed,
            DiscoveryModeSelection::DisabledFailClosed,
        ),
        Ok(())
    );
    assert_eq!(
        validate_direct_lan_forbids_relay_and_discovery(
            DIRECT_LAN_STREAM_PROFILE,
            RelayModeSelection::OperatorAllowlistOnly,
            DiscoveryModeSelection::DisabledFailClosed,
        ),
        Err(MeshRelayIssue::DirectLanForbidsRelayOrDiscovery)
    );
    assert_eq!(
        validate_direct_lan_forbids_relay_and_discovery(
            DIRECT_LAN_STREAM_PROFILE,
            RelayModeSelection::DisabledFailClosed,
            DiscoveryModeSelection::PerScopeEncryptedSignedHintsOnly,
        ),
        Err(MeshRelayIssue::DirectLanForbidsRelayOrDiscovery)
    );

    let mut transport_prof = profile(TransportAdapterKind::IrohLive, false);
    transport_prof.profile_id = MESH_RELAY_PROFILE_ID.to_string();
    assert_eq!(validate_mesh_relay_profile(&transport_prof, &profile_descriptor()), Ok(()));

    let mut direct_prof = transport_prof.clone();
    direct_prof.profile_id = DIRECT_LAN_STREAM_PROFILE.to_string();
    assert_eq!(
        validate_mesh_relay_profile(&direct_prof, &profile_descriptor()),
        Err(MeshRelayIssue::DirectLanForbidsRelayOrDiscovery)
    );

    let mut zero_rtt_desc = profile_descriptor();
    zero_rtt_desc.zero_rtt_policy = ZeroRttPolicy::Attempted;
    assert_eq!(
        validate_mesh_relay_profile(&transport_prof, &zero_rtt_desc),
        Err(MeshRelayIssue::ZeroRttEarlyDataDenied)
    );

    for blocked in [
        "https://use1-1.relay.iroh.network",
        "https://euw1-1.relay.n0.computer",
        "https://relay.iroh.link",
        "http://relay.cluster.internal:3340",
        "https://user:pass@relay.cluster.internal",
        "https://0.0.0.0:3340",
    ] {
        assert!(OperatorRelayUrl::parse(blocked).is_err(), "must reject {blocked}");
    }
    assert_eq!(
        OperatorRelayUrl::parse("https://use1-1.relay.iroh.network"),
        Err(MeshRelayIssue::PublicDefaultRelayProhibited)
    );
}

#[test]
fn scope_keys_forbid_wildcards_cluster_wide_keys_and_cross_scope_reuse() {
    let cluster = ClusterId::new("cluster-prod-1").expect("cluster");
    let scope_a = RecipientScopeId::new("scope-raft-east").expect("scope a");
    let scope_b = RecipientScopeId::new("scope-raft-west").expect("scope b");
    let m1 = MemberId::new("member-1").expect("m1");
    let m3 = MemberId::new("member-3").expect("m3");
    assert_eq!(RecipientScopeId::new("*"), Err(MeshRelayIssue::WildcardScopeProhibited));
    assert_eq!(RecipientScopeId::new("cluster-all"), Err(MeshRelayIssue::WildcardScopeProhibited));

    let mut rec_a = alloc::collections::BTreeSet::new();
    rec_a.insert(m1);
    let base = ScopeKeyRegistry::new(cluster.clone());
    assert_eq!(
        provision_scope_key(&base, ScopeKeyDescriptor {
            key_id: ScopeKeyId::new(SCOPE_KEY_A1).expect("ka1"),
            cluster_id: cluster.clone(),
            scope_id: scope_a.clone(),
            membership_epoch: MembershipEpoch::new(1).expect("e1"),
            key_generation: ScopeKeyGeneration::new(1).expect("kg1"),
            provisioning_source: KeyProvisioningSource::ClusterWideSharedKey,
            authorized_recipients: rec_a.clone(),
        }),
        Err(MeshRelayIssue::ClusterWideKeyProhibited)
    );

    let reg = provision_scope_key(&base, ScopeKeyDescriptor {
        key_id: ScopeKeyId::new(SCOPE_KEY_A1).expect("ka1"),
        cluster_id: cluster.clone(),
        scope_id: scope_a,
        membership_epoch: MembershipEpoch::new(1).expect("e1"),
        key_generation: ScopeKeyGeneration::new(1).expect("kg1"),
        provisioning_source: KeyProvisioningSource::OutOfBandOperatorBootstrap {
            authority_ref: CA_BOOTSTRAP_REF.to_string(),
        },
        authorized_recipients: rec_a,
    })
    .expect("provision A");

    let mut rec_b = alloc::collections::BTreeSet::new();
    rec_b.insert(m3);
    assert_eq!(
        provision_scope_key(&reg, ScopeKeyDescriptor {
            key_id: ScopeKeyId::new(SCOPE_KEY_A1).expect("reused"),
            cluster_id: cluster,
            scope_id: scope_b,
            membership_epoch: MembershipEpoch::new(1).expect("e1"),
            key_generation: ScopeKeyGeneration::new(1).expect("kg1"),
            provisioning_source: KeyProvisioningSource::OutOfBandOperatorBootstrap {
                authority_ref: CA_BOOTSTRAP_REF.to_string(),
            },
            authorized_recipients: rec_b,
        }),
        Err(MeshRelayIssue::CrossScopeKeyReuseProhibited)
    );
}
