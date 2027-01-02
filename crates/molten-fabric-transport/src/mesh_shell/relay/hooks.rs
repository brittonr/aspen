//! Native `iroh 1.5` `EndpointHooks` admission, `FallbackMode::Never` DNS hardening,
//! and strict profile separation (`direct-lan` vs `molten-iroh-mesh-relay-v1`).

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]
// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;

const REJECT_CODE: u32 = 1;
const REJECT_REASON: &[u8] = b"molten-mesh-pool-v2-admission-denied";

/// Builds an `iroh::dns::DnsResolver` configured with `iroh::dns::FallbackMode::Never` so public
/// fallback DNS nameservers are never queried.
pub fn build_hardened_dns_resolver() -> iroh::dns::DnsResolver {
    iroh::dns::DnsResolver::builder().with_fallback_mode(iroh::dns::FallbackMode::Never).build()
}

/// Explicitly selected profile mode for a pooled endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ProfileMode {
    /// Strictly direct-LAN / loopback fail-closed mode: `RelayMode::Disabled`, no discovery.
    DirectLanStrict,
    /// Opt-in `molten-iroh-mesh-relay-v1` mode with operator-allowlisted self-hosted relays and
    /// per-scope encrypted signed address hints.
    RelayOptIn {
        descriptor: MeshRelayProfileDescriptor,
        allowlist: OperatorRelayAllowlist,
        relay_urls: Vec<OperatorRelayUrl>,
    },
}

impl ProfileMode {
    /// Validates the selected profile mode and produces the corresponding `iroh::RelayMode`.
    pub fn resolve_relay_mode(&self) -> Result<iroh::RelayMode, FrameError> {
        match self {
            Self::DirectLanStrict => {
                validate_direct_lan_forbids_relay_and_discovery(
                    DIRECT_LAN_STREAM_PROFILE,
                    RelayModeSelection::DisabledFailClosed,
                    DiscoveryModeSelection::DisabledFailClosed,
                )
                .map_err(FrameError::Relay)?;
                Ok(iroh::RelayMode::Disabled)
            }
            Self::RelayOptIn {
                descriptor,
                allowlist,
                relay_urls,
            } => {
                if descriptor.profile_id == DIRECT_LAN_STREAM_PROFILE {
                    return Err(FrameError::Relay(MeshRelayIssue::DirectLanForbidsRelayOrDiscovery));
                }
                if descriptor.profile_id != MESH_RELAY_PROFILE_ID {
                    return Err(FrameError::Relay(MeshRelayIssue::InvalidProfile));
                }
                if relay_urls.is_empty() {
                    return Err(FrameError::Relay(MeshRelayIssue::EmptyAllowlist));
                }
                let mut parsed_urls = Vec::with_capacity(relay_urls.len());
                for url in relay_urls {
                    allowlist.admit_relay(url).map_err(FrameError::Relay)?;
                    let relay_url: iroh::RelayUrl =
                        url.as_str().parse().map_err(|_| FrameError::Relay(MeshRelayIssue::InvalidRelayUrl))?;
                    parsed_urls.push(relay_url);
                }
                Ok(iroh::RelayMode::Custom(iroh::RelayMap::from_iter(parsed_urls)))
            }
        }
    }

    pub const fn is_direct_lan(&self) -> bool {
        matches!(self, Self::DirectLanStrict)
    }
}

/// Admitted peer identity and service-authority references checked in pre-stream hooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerAdmission {
    pub endpoint_id: iroh::EndpointId,
    pub authority: PeerIdentityRefs,
}

#[derive(Debug)]
struct AdmissionTable {
    active_generation: MeshGeneration,
    is_direct_lan: bool,
    admitted: std::collections::BTreeMap<iroh::EndpointId, PeerIdentityRefs>,
    revoked: std::collections::BTreeSet<iroh::EndpointId>,
}

/// Thread-safe peer admission policy shared between `IrohPeerMesh` and its `iroh` `EndpointHooks`.
#[derive(Debug, Clone)]
pub struct AdmissionPolicy {
    inner: std::sync::Arc<std::sync::RwLock<AdmissionTable>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PeerTopologyMode {
    DirectLan,
    RelayedMesh,
}

impl AdmissionPolicy {
    pub fn new(initial_generation: MeshGeneration, topology: PeerTopologyMode) -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::RwLock::new(AdmissionTable {
                active_generation: initial_generation,
                is_direct_lan: matches!(topology, PeerTopologyMode::DirectLan),
                admitted: std::collections::BTreeMap::new(),
                revoked: std::collections::BTreeSet::new(),
            })),
        }
    }

    pub fn admit_peer(&self, peer: PeerAdmission) -> Result<(), FrameError> {
        if !peer.authority.has_service_authority() {
            return Err(FrameError::Pool(MeshPoolIssue::MissingServiceAuthority));
        }
        let mut guard = self.inner.write().map_err(|_| FrameError::LockPoisoned("admission-policy"))?;
        if guard.revoked.contains(&peer.endpoint_id) {
            return Err(FrameError::Relay(MeshRelayIssue::MemberRevoked));
        }
        let count =
            u32::try_from(guard.admitted.len()).map_err(|_| FrameError::Pool(MeshPoolIssue::CounterOverflow))?;
        if !guard.admitted.contains_key(&peer.endpoint_id) && count >= MAX_PEER_POOL_CAPACITY {
            return Err(FrameError::Pool(MeshPoolIssue::PoolCapacityExhausted));
        }
        guard.admitted.insert(peer.endpoint_id, peer.authority);
        Ok(())
    }

    pub fn revoke_peer(&self, endpoint_id: iroh::EndpointId) -> Result<bool, FrameError> {
        let mut guard = self.inner.write().map_err(|_| FrameError::LockPoisoned("admission-policy"))?;
        let was_present = guard.admitted.remove(&endpoint_id).is_some();
        guard.revoked.insert(endpoint_id);
        Ok(was_present)
    }

    pub fn set_active_generation(&self, generation: MeshGeneration) -> Result<(), FrameError> {
        let mut guard = self.inner.write().map_err(|_| FrameError::LockPoisoned("admission-policy"))?;
        if generation <= guard.active_generation {
            return Err(FrameError::Pool(MeshPoolIssue::GenerationDidNotAdvance {
                active: guard.active_generation.get(),
                proposed: generation.get(),
            }));
        }
        guard.active_generation = generation;
        Ok(())
    }

    pub fn active_generation(&self) -> Result<MeshGeneration, FrameError> {
        let guard = self.inner.read().map_err(|_| FrameError::LockPoisoned("admission-policy"))?;
        Ok(guard.active_generation)
    }

    pub fn verify_peer_admitted(
        &self,
        endpoint_id: iroh::EndpointId,
        alpn_bytes: &[u8],
    ) -> Result<PeerIdentityRefs, FrameError> {
        let guard = self.inner.read().map_err(|_| FrameError::LockPoisoned("admission-policy"))?;
        if guard.revoked.contains(&endpoint_id) {
            return Err(FrameError::Relay(MeshRelayIssue::MemberRevoked));
        }
        let alpn_str =
            std::str::from_utf8(alpn_bytes).map_err(|_| FrameError::Pool(MeshPoolIssue::MixedProfileRejected))?;
        let alpn = MeshAlpn::new(alpn_str).map_err(FrameError::Pool)?;
        let Some(authority) = guard.admitted.get(&endpoint_id).cloned() else {
            return Err(FrameError::PeerNotAdmitted);
        };
        let mesh_id = MeshEndpointId::new(&format!("iroh:{endpoint_id}")).map_err(FrameError::Pool)?;
        let handshake = MeshPeerHandshake {
            profile_id: MESH_POOL_PROFILE_ID.to_owned(),
            endpoint_id: mesh_id,
            alpn,
            generation: guard.active_generation,
            completion: HandshakeCompletion::FullHandshakeEstablished,
            peer_authority: authority.clone(),
        };
        let _key = admit_mesh_pool_peer(&handshake, guard.active_generation).map_err(FrameError::Pool)?;
        debug_assert!(!guard.revoked.contains(&endpoint_id));
        debug_assert!(authority.has_service_authority());
        Ok(authority)
    }

    fn allows_outgoing_target(&self, remote_addr: &iroh::EndpointAddr, alpn: &[u8]) -> bool {
        if alpn != MESH_POOL_V2_ALPN.as_bytes() {
            return false;
        }
        let Ok(guard) = self.inner.read() else {
            return false;
        };
        if guard.revoked.contains(&remote_addr.id) || !guard.admitted.contains_key(&remote_addr.id) {
            return false;
        }
        if guard.is_direct_lan && remote_addr.addrs.iter().any(|addr| matches!(addr, iroh::TransportAddr::Relay(_))) {
            return false;
        }
        true
    }
}

/// Native `iroh 1.5` `EndpointHooks` enforcing fail-closed pre-stream `(EndpointId, Alpn)` and
/// `direct-lan` relay prohibition on both outbound dials (`before_connect`) and completed
/// handshakes (`after_handshake`).
#[derive(Debug, Clone)]
pub struct AdmissionGuard {
    policy: AdmissionPolicy,
}

impl AdmissionGuard {
    pub const fn new(policy: AdmissionPolicy) -> Self {
        Self { policy }
    }
}

impl iroh::endpoint::EndpointHooks for AdmissionGuard {
    async fn before_connect<'a>(
        &'a self,
        remote_addr: &'a iroh::EndpointAddr,
        alpn: &'a [u8],
    ) -> iroh::endpoint::BeforeConnectOutcome {
        if self.policy.allows_outgoing_target(remote_addr, alpn) {
            iroh::endpoint::BeforeConnectOutcome::Accept
        } else {
            iroh::endpoint::BeforeConnectOutcome::Reject
        }
    }

    async fn after_handshake<'a>(
        &'a self,
        conn: &'a iroh::endpoint::Connection,
    ) -> iroh::endpoint::AfterHandshakeOutcome {
        if self.policy.verify_peer_admitted(conn.remote_id(), conn.alpn()).is_ok() {
            iroh::endpoint::AfterHandshakeOutcome::Accept
        } else {
            iroh::endpoint::AfterHandshakeOutcome::Reject {
                error_code: iroh::endpoint::VarInt::from_u32(REJECT_CODE),
                reason: REJECT_REASON.to_vec(),
            }
        }
    }
}
