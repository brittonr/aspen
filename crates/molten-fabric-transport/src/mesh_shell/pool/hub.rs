//! Shared-runtime `IrohPeerMesh` lifecycle: bind, admission, generation rotation, and eviction.

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]
// r[impl molten.fabric_transport.bounded_concurrent_ingress]

use super::*;

pub(super) const POOL_CLOSE_CODE: u32 = 0;

pub(super) struct LiveState {
    pub(super) pool_state: MeshPoolState,
    pub(super) connections: std::collections::BTreeMap<PoolConnectionKey, iroh::endpoint::Connection>,
    pub(super) ack_tracker: MultiplexAckTracker,
}

/// Shared-runtime pooled QUIC shell over `molten/mesh-pool/2`.
pub struct IrohPeerMesh {
    pub(in crate::overlay) endpoint: iroh::Endpoint,
    local_addr: std::net::SocketAddr,
    pub(in crate::overlay) config: PeerHubConfig,
    pub(in crate::overlay) policy: AdmissionPolicy,
    pub(super) inner: std::sync::Arc<tokio::sync::Mutex<LiveState>>,
    pub(super) next_stream_id: std::sync::atomic::AtomicU64,
    pub(super) handshakes_completed: std::sync::atomic::AtomicU64,
    pub(super) pool_hits: std::sync::atomic::AtomicU64,
}

impl std::fmt::Debug for IrohPeerMesh {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IrohPeerMesh")
            .field("endpoint_id", &self.endpoint.id())
            .field("local_addr", &self.local_addr)
            .field("profile_mode", &self.config.profile_mode)
            .finish()
    }
}

impl IrohPeerMesh {
    /// Binds a shared-runtime `molten/mesh-pool/2` endpoint with native `iroh 1.5` `EndpointHooks`
    /// (`before_connect` + `after_handshake`) and hardened `FallbackMode::Never` DNS resolver.
    pub async fn bind(
        bind_addr: std::net::SocketAddr,
        capability: EndpointCapability,
        config: PeerHubConfig,
        hint_lookup: Option<EncryptedSignedHintLookup>,
    ) -> Result<Self, FrameError> {
        if config.profile_mode.is_direct_lan() && hint_lookup.is_some() {
            return Err(FrameError::Relay(MeshRelayIssue::DirectLanForbidsRelayOrDiscovery));
        }
        if config.max_per_peer_inflight_ops == 0 {
            return Err(FrameError::Pool(MeshPoolIssue::ZeroBound("max-per-peer-inflight-ops")));
        }
        if !capability.permits_listener_bind(bind_addr) && !capability.permits_client_bind(bind_addr) {
            return Err(FrameError::EndpointBindFailed(
                "endpoint requires explicit loopback or admitted unicast bind".to_owned(),
            ));
        }
        let relay_mode = config.profile_mode.resolve_relay_mode()?;
        let topology = if config.profile_mode.is_direct_lan() {
            super::super::relay::PeerTopologyMode::DirectLan
        } else {
            super::super::relay::PeerTopologyMode::RelayedMesh
        };
        let policy = AdmissionPolicy::new(config.initial_generation, topology);
        let hooks = AdmissionGuard::new(policy.clone());
        let idle = std::time::Duration::from_millis(config.bounds.idle_timeout_ms.get())
            .try_into()
            .map_err(|err: iroh::endpoint::VarIntBoundsExceeded| FrameError::EndpointBindFailed(err.to_string()))?;
        let transport_cfg = iroh::endpoint::QuicTransportConfig::builder()
            .max_concurrent_bidi_streams(config.bounds.stream_budget.max_bidi_streams.get().into())
            .max_concurrent_uni_streams(config.bounds.stream_budget.max_uni_streams.get().into())
            .max_idle_timeout(Some(idle))
            .build();
        let mut builder = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
            .relay_mode(relay_mode)
            .dns_resolver(build_hardened_dns_resolver())
            .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
            .clear_ip_transports()
            .bind_addr(bind_addr)
            .map_err(|err| FrameError::EndpointBindFailed(err.to_string()))?
            .secret_key(capability.secret_key)
            .alpns(vec![MESH_POOL_V2_ALPN.as_bytes().to_vec()])
            .hooks(hooks)
            .transport_config(transport_cfg);
        if let Some(lookup) = hint_lookup {
            builder = builder.address_lookup(lookup);
        }
        let endpoint = builder.bind().await.map_err(|err| FrameError::EndpointBindFailed(err.to_string()))?;
        let local_addr = endpoint.bound_sockets().into_iter().next().unwrap_or(bind_addr);
        let inner = LiveState {
            pool_state: MeshPoolState::new(config.bounds, config.initial_generation),
            connections: std::collections::BTreeMap::new(),
            ack_tracker: MultiplexAckTracker::new(config.bounds.stream_budget.max_inflight_frames),
        };
        debug_assert!(config.max_per_peer_inflight_ops > 0);
        debug_assert!(inner.connections.is_empty());
        Ok(Self {
            endpoint,
            local_addr,
            config,
            policy,
            inner: std::sync::Arc::new(tokio::sync::Mutex::new(inner)),
            next_stream_id: std::sync::atomic::AtomicU64::new(1),
            handshakes_completed: std::sync::atomic::AtomicU64::new(0),
            pool_hits: std::sync::atomic::AtomicU64::new(0),
        })
    }

    pub fn local_endpoint_id(&self) -> iroh::EndpointId {
        self.endpoint.id()
    }

    pub const fn local_addr(&self) -> std::net::SocketAddr {
        self.local_addr
    }

    pub fn endpoint(&self) -> &iroh::Endpoint {
        &self.endpoint
    }

    pub fn explicit_target(&self) -> PeerTargetAddr {
        PeerTargetAddr::Explicit(iroh::EndpointAddr::from_parts(self.endpoint.id(), [iroh::TransportAddr::Ip(
            self.local_addr,
        )]))
    }

    pub fn admit_peer(&self, peer: PeerAdmission) -> Result<(), FrameError> {
        self.policy.admit_peer(peer)
    }

    pub async fn revoke_peer(&self, endpoint_id: iroh::EndpointId) -> Result<bool, FrameError> {
        let was_present = self.policy.revoke_peer(endpoint_id)?;
        let mesh_id = MeshEndpointId::new(&format!("iroh:{endpoint_id}")).map_err(FrameError::Pool)?;
        let mut guard = self.inner.lock().await;
        let keys = guard.connections.keys().filter(|key| key.endpoint_id == mesh_id).cloned().collect::<Vec<_>>();
        for key in keys {
            if let Some(conn) = guard.connections.remove(&key) {
                conn.close(iroh::endpoint::VarInt::from_u32(POOL_CLOSE_CODE), b"peer-revoked");
            }
            guard.pool_state.connections.remove(&key);
        }
        Ok(was_present)
    }

    pub async fn snapshot(&self) -> Result<HubSnapshot, FrameError> {
        let guard = self.inner.lock().await;
        Ok(HubSnapshot {
            active_generation: guard.pool_state.active_generation,
            pooled_connections: guard.pool_state.connection_count().map_err(FrameError::Pool)?,
            pending_ack_streams: guard.ack_tracker.pending_count().map_err(FrameError::Pool)?,
            handshakes_completed: self.handshakes_completed.load(std::sync::atomic::Ordering::Relaxed),
            pool_hits: self.pool_hits.load(std::sync::atomic::Ordering::Relaxed),
            evicted_count: guard.pool_state.evicted_count,
            drained_count: guard.pool_state.drained_count,
        })
    }

    /// Rotates active pool generation strictly forward, closing idle prior-generation connections
    /// immediately and marking active ones `Draining` until their in-flight streams finish.
    pub async fn rotate_generation(
        &self,
        next_generation: MeshGeneration,
    ) -> Result<GenerationRotationOutcome, FrameError> {
        let mut guard = self.inner.lock().await;
        let outcome = rotate_pool_generation(&guard.pool_state, next_generation).map_err(FrameError::Pool)?;
        for closed_key in &outcome.closed_idle_keys {
            if let Some(conn) = guard.connections.remove(closed_key) {
                conn.close(iroh::endpoint::VarInt::from_u32(POOL_CLOSE_CODE), b"generation-rotated");
            }
        }
        guard.pool_state = outcome.next_state.clone();
        self.policy.set_active_generation(next_generation)?;
        Ok(outcome)
    }

    /// Sweeps idle connections exceeding `idle_timeout_ms`.
    pub async fn evict_idle(&self, now_ms: MeshTickMs) -> Result<IdleSweepOutcome, FrameError> {
        let mut guard = self.inner.lock().await;
        let outcome = evict_expired_idle_connections(&guard.pool_state, now_ms).map_err(FrameError::Pool)?;
        for evicted_key in &outcome.evicted_keys {
            if let Some(conn) = guard.connections.remove(evicted_key) {
                conn.close(iroh::endpoint::VarInt::from_u32(POOL_CLOSE_CODE), b"idle-evicted");
            }
        }
        guard.pool_state = outcome.next_state.clone();
        Ok(outcome)
    }

    pub async fn close(self) {
        let drained = {
            let mut guard = self.inner.lock().await;
            std::mem::take(&mut guard.connections).into_values().collect::<Vec<_>>()
        };
        for conn in drained {
            conn.close(iroh::endpoint::VarInt::from_u32(POOL_CLOSE_CODE), b"mesh-shutdown");
        }
        self.endpoint.close().await;
    }
}
