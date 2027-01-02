//! Relay profile descriptors, allowlists, and scope-key provisioning helpers.

use super::super::support::*;

pub(super) fn relay_descriptor() -> TestResult<molten_fabric_transport::MeshRelayProfileDescriptor> {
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

pub(super) fn operator_allowlist()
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

pub(super) struct LookupSpec<'a> {
    pub(super) reader: &'a str,
    pub(super) scope: &'a str,
    pub(super) is_loopback_allowed: bool,
}

pub(super) fn build_lookup(
    spec: LookupSpec<'_>,
) -> TestResult<molten_fabric_transport::mesh_shell::EncryptedSignedHintLookup> {
    let re = |e: molten_fabric_transport::MeshRelayIssue| e.code().to_owned();
    let (allowlist, _) = operator_allowlist()?;
    debug_assert!(!spec.reader.is_empty());
    debug_assert!(!spec.scope.is_empty());
    molten_fabric_transport::mesh_shell::EncryptedSignedHintLookup::new(
        molten_fabric_transport::mesh_shell::HintResolverConfig {
            profile: relay_descriptor()?,
            allowlist,
            address_policy: molten_fabric_transport::AddressClassPolicy {
                loopback: if spec.is_loopback_allowed {
                    molten_fabric_transport::LoopbackAddressPolicy::ExplicitLocalTestOnly
                } else {
                    molten_fabric_transport::LoopbackAddressPolicy::Prohibited
                },
            },
            cluster_id: molten_fabric_transport::ClusterId::new("cluster-aspen").map_err(re)?,
            recipient_scope: molten_fabric_transport::RecipientScopeId::new(spec.scope).map_err(re)?,
            reader_member_id: molten_fabric_transport::MemberId::new(spec.reader).map_err(re)?,
            initial_epoch: molten_fabric_transport::MembershipEpoch::new(1).map_err(re)?,
        },
    )
    .map_err(|e| e.to_string())
}

pub(super) fn provision_and_rotate(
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
    debug_assert_ne!(old_key.key_id(), rotated_key.key_id());
    debug_assert!(rotated_key.key_id().as_str().starts_with("blake3:"));
    Ok(())
}
