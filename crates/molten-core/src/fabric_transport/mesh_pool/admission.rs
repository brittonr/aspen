//! Versioned profile admission and mixed-peer rejection for `molten-iroh-mesh-pool-v2`.

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum HandshakeCompletion {
    FullHandshakeEstablished,
    EarlyDataZeroRtt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshPeerHandshake {
    pub profile_id: String,
    pub endpoint_id: MeshEndpointId,
    pub alpn: MeshAlpn,
    pub generation: MeshGeneration,
    pub completion: HandshakeCompletion,
    pub peer_authority: crate::fabric_transport::PeerIdentityRefs,
}

/// Validates that a transport profile and protocol descriptor cleanly select
/// `molten-iroh-mesh-pool-v2` (`molten/mesh-pool/2`) without mixing legacy or
/// `direct-lan` profiles.
pub fn validate_mesh_pool_profile(
    profile: &crate::fabric_transport::TransportProfile,
    protocol: &crate::fabric_transport::ProtocolDescriptor,
    bounds: &MeshPoolBounds,
) -> Result<(), MeshPoolIssue> {
    if profile.profile_id != MESH_POOL_PROFILE_ID || protocol.alpn != MESH_POOL_V2_ALPN {
        return Err(MeshPoolIssue::MixedProfileRejected);
    }
    if crate::fabric_transport::validate_transport_profile(profile).is_err()
        || crate::fabric_transport::validate_protocol_descriptor(profile, protocol).is_err()
    {
        return Err(MeshPoolIssue::InvalidProfile);
    }
    if !profile.capabilities.contains(&crate::fabric_transport::TransportCapability::UnidirectionalStreams)
        || !protocol
            .requested_capabilities
            .contains(&crate::fabric_transport::TransportCapability::UnidirectionalStreams)
    {
        return Err(MeshPoolIssue::InvalidProfile);
    }
    if bounds.idle_timeout_ms.get() > bounds.total_timeout_ms.get() {
        return Err(MeshPoolIssue::TimeoutWindowInvalid);
    }
    let total_streams = bounds.stream_budget.total_streams_per_connection()?;
    let frame_bytes = bounds.max_frame_bytes.get();
    let is_over_session_or_stream_limit = u64::from(bounds.capacity.get()) > profile.limits.max_sessions
        || total_streams > profile.limits.max_streams_per_session;
    let is_over_frame_limit = frame_bytes > protocol.framing.max_frame_bytes
        || frame_bytes > profile.limits.max_queued_bytes
        || frame_bytes > profile.limits.max_inflight_bytes;
    if is_over_session_or_stream_limit || is_over_frame_limit {
        return Err(MeshPoolIssue::BoundExceeded {
            field: "profile-limits",
            actual: frame_bytes,
            maximum: protocol.framing.max_frame_bytes,
        });
    }
    debug_assert_eq!(profile.profile_id, MESH_POOL_PROFILE_ID);
    debug_assert!(bounds.idle_timeout_ms.get() <= bounds.total_timeout_ms.get());
    Ok(())
}

/// Admits a peer handshake strictly for `molten-iroh-mesh-pool-v2` at the active
/// generation, rejecting 0-RTT early data, mixed-profile ALPNs, missing service
/// authority, and stale generations fail-closed.
pub fn admit_mesh_pool_peer(
    handshake: &MeshPeerHandshake,
    active_generation: MeshGeneration,
) -> Result<PoolConnectionKey, MeshPoolIssue> {
    match handshake.completion {
        HandshakeCompletion::EarlyDataZeroRtt => return Err(MeshPoolIssue::EarlyDataDenied),
        HandshakeCompletion::FullHandshakeEstablished => {}
    }
    if handshake.profile_id != MESH_POOL_PROFILE_ID || !handshake.alpn.is_mesh_pool_v2() {
        return Err(MeshPoolIssue::MixedProfileRejected);
    }
    if !handshake.peer_authority.has_service_authority() {
        return Err(MeshPoolIssue::MissingServiceAuthority);
    }
    if handshake.generation != active_generation {
        return Err(MeshPoolIssue::StaleGeneration {
            active: active_generation.get(),
            observed: handshake.generation.get(),
        });
    }
    debug_assert_eq!(handshake.completion, HandshakeCompletion::FullHandshakeEstablished);
    debug_assert_eq!(handshake.generation, active_generation);
    Ok(PoolConnectionKey {
        endpoint_id: handshake.endpoint_id.clone(),
        alpn: handshake.alpn.clone(),
        generation: handshake.generation,
    })
}
