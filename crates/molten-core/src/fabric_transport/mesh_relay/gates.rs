//! Profile separation (`molten-iroh-mesh-relay-v1` vs `molten-iroh-direct-lan-stream-v1`)
//! and independent per-operation authority verification.

// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RelayModeSelection {
    DisabledFailClosed,
    OperatorAllowlistOnly,
    PublicDefaultFallback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DiscoveryModeSelection {
    DisabledFailClosed,
    PerScopeEncryptedSignedHintsOnly,
    PlaintextOrPublicFallback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SecondaryPlaintextChannelPolicy {
    Prohibited,
    Permitted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ZeroRttPolicy {
    Denied,
    Attempted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum MembershipStatus {
    Active,
    Revoked,
    Absent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshRelayProfileDescriptor {
    pub profile_id: String,
    pub relay_mode: RelayModeSelection,
    pub discovery_mode: DiscoveryModeSelection,
    pub secondary_plaintext_policy: SecondaryPlaintextChannelPolicy,
    pub zero_rtt_policy: ZeroRttPolicy,
    pub max_clock_skew_ms: HintClockSkewMs,
    pub max_hint_ttl_ms: HintTtlMs,
    pub max_addrs_per_hint: HintAddrLimit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayOperationAuthorityCheck {
    pub connection_remote_id: crate::fabric_transport::MeshEndpointId,
    pub expected_member_endpoint: crate::fabric_transport::MeshEndpointId,
    pub zero_rtt: ZeroRttPolicy,
    pub membership_status: MembershipStatus,
    pub peer_authority: crate::fabric_transport::PeerIdentityRefs,
}

/// Keeps `molten-iroh-direct-lan-stream-v1` strictly fail-closed against any
/// relay or discovery fallback (including `SignedAddressHint` or self-hosted
/// relays).
pub fn validate_direct_lan_forbids_relay_and_discovery(
    profile_id: &str,
    relay_mode: RelayModeSelection,
    discovery_mode: DiscoveryModeSelection,
) -> Result<(), MeshRelayIssue> {
    if profile_id != crate::fabric_transport::DIRECT_LAN_STREAM_PROFILE {
        return Ok(());
    }
    match (relay_mode, discovery_mode) {
        (RelayModeSelection::DisabledFailClosed, DiscoveryModeSelection::DisabledFailClosed) => Ok(()),
        (
            RelayModeSelection::OperatorAllowlistOnly | RelayModeSelection::PublicDefaultFallback,
            DiscoveryModeSelection::DisabledFailClosed
            | DiscoveryModeSelection::PerScopeEncryptedSignedHintsOnly
            | DiscoveryModeSelection::PlaintextOrPublicFallback,
        )
        | (
            RelayModeSelection::DisabledFailClosed,
            DiscoveryModeSelection::PerScopeEncryptedSignedHintsOnly
            | DiscoveryModeSelection::PlaintextOrPublicFallback,
        ) => Err(MeshRelayIssue::DirectLanForbidsRelayOrDiscovery),
    }
}

/// Validates that a transport profile and relay descriptor cleanly select
/// `molten-iroh-mesh-relay-v1` without fallback to public relays, plaintext
/// address distribution, or 0-RTT early data.
pub fn validate_mesh_relay_profile(
    transport_profile: &crate::fabric_transport::TransportProfile,
    descriptor: &MeshRelayProfileDescriptor,
) -> Result<(), MeshRelayIssue> {
    if transport_profile.profile_id == crate::fabric_transport::DIRECT_LAN_STREAM_PROFILE
        || descriptor.profile_id == crate::fabric_transport::DIRECT_LAN_STREAM_PROFILE
    {
        return Err(MeshRelayIssue::DirectLanForbidsRelayOrDiscovery);
    }
    if transport_profile.profile_id != MESH_RELAY_PROFILE_ID || descriptor.profile_id != MESH_RELAY_PROFILE_ID {
        return Err(MeshRelayIssue::InvalidProfile);
    }
    if crate::fabric_transport::validate_transport_profile(transport_profile).is_err() {
        return Err(MeshRelayIssue::InvalidProfile);
    }
    match descriptor.relay_mode {
        RelayModeSelection::OperatorAllowlistOnly => {}
        RelayModeSelection::PublicDefaultFallback => return Err(MeshRelayIssue::PublicDefaultRelayProhibited),
        RelayModeSelection::DisabledFailClosed => return Err(MeshRelayIssue::InvalidProfile),
    }
    match descriptor.discovery_mode {
        DiscoveryModeSelection::PerScopeEncryptedSignedHintsOnly => {}
        DiscoveryModeSelection::PlaintextOrPublicFallback => {
            return Err(MeshRelayIssue::SecondaryPlaintextChannelProhibited);
        }
        DiscoveryModeSelection::DisabledFailClosed => return Err(MeshRelayIssue::InvalidProfile),
    }
    match descriptor.secondary_plaintext_policy {
        SecondaryPlaintextChannelPolicy::Prohibited => {}
        SecondaryPlaintextChannelPolicy::Permitted => {
            return Err(MeshRelayIssue::SecondaryPlaintextChannelProhibited);
        }
    }
    debug_assert_eq!(descriptor.profile_id, MESH_RELAY_PROFILE_ID);
    debug_assert_eq!(descriptor.relay_mode, RelayModeSelection::OperatorAllowlistOnly);
    match descriptor.zero_rtt_policy {
        ZeroRttPolicy::Denied => Ok(()),
        ZeroRttPolicy::Attempted => Err(MeshRelayIssue::ZeroRttEarlyDataDenied),
    }
}

/// Verifies independent per-operation authority after locating a peer via
/// `molten-iroh-mesh-relay-v1`: denies 0-RTT early data, mismatched
/// `Connection::remote_id()`, inactive/revoked membership, and missing
/// UCAN/Basalt service authority.
pub fn verify_mesh_relay_operation_authority(check: &RelayOperationAuthorityCheck) -> Result<(), MeshRelayIssue> {
    match check.zero_rtt {
        ZeroRttPolicy::Attempted => return Err(MeshRelayIssue::ZeroRttEarlyDataDenied),
        ZeroRttPolicy::Denied => {}
    }
    if check.connection_remote_id != check.expected_member_endpoint {
        return Err(MeshRelayIssue::RemoteEndpointIdMismatch);
    }
    match check.membership_status {
        MembershipStatus::Active => {}
        MembershipStatus::Revoked => return Err(MeshRelayIssue::MemberRevoked),
        MembershipStatus::Absent => return Err(MeshRelayIssue::InactiveMembership),
    }
    if !check.peer_authority.has_service_authority() {
        return Err(MeshRelayIssue::MissingOperationAuthority);
    }
    Ok(())
}
