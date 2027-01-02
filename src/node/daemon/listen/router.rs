//! Shared extensible native `iroh::protocol::Router` for continuous event-driven daemon mode.
//!
//! Registers ONLY explicitly enabled, currently implemented ALPN protocol handlers and configures
//! the underlying `iroh::Endpoint` with that exact ALPN allowlist so unimplemented or disabled
//! ALPNs are never advertised and fail closed at QUIC TLS handshake.

// r[impl molten.node_runtime.event_driven_daemon_and_wal_recovery]

use iroh::protocol::ProtocolHandler;

pub use super::handlers::AspenSuppressedGossipHandler;
pub use super::handlers::MeshPoolRouterHandler;

/// Exact wire ALPN constant for pooled multiplexed mesh transport (`molten/mesh-pool/2`).
pub const CONTINUOUS_MESH_POOL_ALPN: &[u8] = molten_core::fabric_transport::mesh_pool::MESH_POOL_V2_ALPN.as_bytes();
/// Exact wire ALPN constant for handle-rooted durable blob streaming (`/iroh-bytes/4`).
pub const CONTINUOUS_IROH_BYTES_ALPN: &[u8] = iroh_blobs::ALPN;
/// Exact wire ALPN constant for Aspen-scoped gossip with plaintext peer-data suppressed
/// (`/iroh-gossip/1`).
pub const CONTINUOUS_IROH_GOSSIP_ALPN: &[u8] = iroh_gossip::ALPN;
/// Exact wire ALPN constant reserved for downstream C4 WIT-RPC (`molten/fabric-wit-rpc/1`).
pub const CONTINUOUS_FABRIC_WIT_RPC_ALPN: &[u8] = molten_wasm_policy_core::witrpc::ALPN.as_bytes();
/// Exact wire ALPN constant reserved for downstream C6 live observation (`molten/observe/1`).
pub const CONTINUOUS_OBSERVE_ALPN: &[u8] = molten_node_host::observability::OBSERVE_PROTOCOL_ALPN.as_bytes();

/// Protocols mountable on the continuous daemon's single shared [`iroh::protocol::Router`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum DaemonProtocolKind {
    MeshPool,
    IrohBytes,
    IrohGossip,
    FabricWitRpc,
    Observe,
}

impl DaemonProtocolKind {
    /// Exact canonical wire ALPN byte slice for this protocol.
    #[must_use]
    pub const fn alpn(self) -> &'static [u8] {
        match self {
            Self::MeshPool => CONTINUOUS_MESH_POOL_ALPN,
            Self::IrohBytes => CONTINUOUS_IROH_BYTES_ALPN,
            Self::IrohGossip => CONTINUOUS_IROH_GOSSIP_ALPN,
            Self::FabricWitRpc => CONTINUOUS_FABRIC_WIT_RPC_ALPN,
            Self::Observe => CONTINUOUS_OBSERVE_ALPN,
        }
    }

    /// Human-readable ALPN label for diagnostics.
    #[must_use]
    pub const fn alpn_str(self) -> &'static str {
        match self {
            Self::MeshPool => molten_core::fabric_transport::mesh_pool::MESH_POOL_V2_ALPN,
            Self::IrohBytes => "/iroh-bytes/4",
            Self::IrohGossip => "/iroh-gossip/1",
            Self::FabricWitRpc => molten_wasm_policy_core::witrpc::ALPN,
            Self::Observe => molten_node_host::observability::OBSERVE_PROTOCOL_ALPN,
        }
    }
}

/// Configuration describing the exact set of implemented protocols to mount on
/// [`ContinuousDaemonRouter`].
#[derive(Default)]
pub struct ContinuousRouterConfig {
    mounts: std::collections::BTreeMap<DaemonProtocolKind, Box<dyn iroh::protocol::DynProtocolHandler>>,
    unimplemented_requests: Vec<DaemonProtocolKind>,
    gossip_plaintext_peer_data_suppressed: bool,
}

impl std::fmt::Debug for ContinuousRouterConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ContinuousRouterConfig")
            .field("mounted_protocols", &self.mounts.keys().collect::<Vec<_>>())
            .field("unimplemented_requests", &self.unimplemented_requests)
            .field("gossip_plaintext_peer_data_suppressed", &self.gossip_plaintext_peer_data_suppressed)
            .finish()
    }
}

impl ContinuousRouterConfig {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Mounts the implemented `molten/mesh-pool/2` handler.
    pub fn mount_mesh_pool(&mut self, handler: MeshPoolRouterHandler) -> crate::failures::Result<&mut Self> {
        self.insert_mount(DaemonProtocolKind::MeshPool, handler)
    }

    /// Mounts the implemented handle-rooted `/iroh-bytes/4` blob handler.
    pub fn mount_iroh_bytes(
        &mut self,
        handler: crate::content_store_adapter::DurableBlobProtocolHandler,
    ) -> crate::failures::Result<&mut Self> {
        self.insert_mount(DaemonProtocolKind::IrohBytes, handler)
    }

    /// Mounts the implemented Aspen-scoped `/iroh-gossip/1` handler with plaintext peer-data
    /// suppressed.
    pub fn mount_suppressed_gossip(
        &mut self,
        handler: AspenSuppressedGossipHandler,
    ) -> crate::failures::Result<&mut Self> {
        self.insert_mount(DaemonProtocolKind::IrohGossip, handler)?;
        self.gossip_plaintext_peer_data_suppressed = true;
        Ok(self)
    }

    /// Mounts an optional downstream protocol (`molten/fabric-wit-rpc/1` or `molten/observe/1`)
    /// ONLY when an actual implemented [`ProtocolHandler`] is supplied.
    pub fn mount_optional_protocol<H: ProtocolHandler>(
        &mut self,
        kind: DaemonProtocolKind,
        handler: H,
    ) -> crate::failures::Result<&mut Self> {
        self.insert_mount(kind, handler)
    }

    /// Records a request for an unimplemented protocol so router admission fails closed at bind
    /// time.
    pub fn request_unimplemented_protocol(&mut self, kind: DaemonProtocolKind) -> &mut Self {
        self.unimplemented_requests.push(kind);
        self
    }

    fn insert_mount<H: ProtocolHandler>(
        &mut self,
        kind: DaemonProtocolKind,
        handler: H,
    ) -> crate::failures::Result<&mut Self> {
        if self.mounts.contains_key(&kind) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "continuous daemon router protocol {} already mounted",
                kind.alpn_str()
            )));
        }
        self.mounts.insert(kind, Box::new(handler));
        Ok(self)
    }
}

/// One shared extensible native [`iroh::protocol::Router`] owned by the continuous daemon.
pub struct ContinuousDaemonRouter {
    router: iroh::protocol::Router,
    endpoint_addr: iroh::EndpointAddr,
    bound_endpoint_id: String,
    mounted_protocols: Vec<DaemonProtocolKind>,
    mounted_alpns: Vec<Vec<u8>>,
    gossip_plaintext_peer_data_suppressed: bool,
}

impl ContinuousDaemonRouter {
    /// Binds one shared endpoint + router using an already-opened node-state capability root.
    ///
    /// Advertises and accepts ONLY the exact ALPNs of explicitly mounted, implemented handlers.
    pub async fn bind_with_root(
        state_root: &crate::node_state::DirectoryRoot,
        bind_addr: Option<std::net::SocketAddr>,
        config: ContinuousRouterConfig,
    ) -> crate::failures::Result<Self> {
        if let Some(unimplemented) = config.unimplemented_requests.first() {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "continuous daemon router refuses unimplemented protocol {}",
                unimplemented.alpn_str()
            )));
        }
        if config.mounts.is_empty() {
            return Err(crate::failures::Failure::invalid_harness(
                "continuous daemon router requires at least one mounted implemented protocol",
            ));
        }
        let identity = crate::credential::parse_identity(&super::super::store::storage::read_preserves(
            state_root,
            &crate::node_state::RelativePath::parse(super::super::vocabulary::settings::IDENTITY_FILE)?,
        )?)?;
        let secret_key = super::endpoints::stable_live_endpoint_secret(state_root, &identity)?;
        let bind_addr = match bind_addr {
            Some(address) => super::endpoints::validate_live_bind_address(address)?,
            None => std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0)),
        };

        let mounted_protocols: Vec<DaemonProtocolKind> = config.mounts.keys().copied().collect();
        let mounted_alpns: Vec<Vec<u8>> = mounted_protocols.iter().map(|kind| kind.alpn().to_vec()).collect();
        let lookup = iroh::address_lookup::memory::MemoryLookup::new();
        let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
            .relay_mode(iroh::RelayMode::Disabled)
            .address_lookup(lookup.clone())
            .alpns(mounted_alpns.clone())
            .clear_ip_transports()
            .bind_addr(bind_addr)
            .map_err(|error| {
                crate::failures::Failure::invalid_harness(format!("continuous router bind addr failed: {error}"))
            })?
            .secret_key(secret_key)
            .bind()
            .await
            .map_err(|error| {
                crate::failures::Failure::invalid_harness(format!("continuous router endpoint bind failed: {error}"))
            })?;
        let endpoint_addr = endpoint.addr();
        let bound_endpoint_id = format!("iroh:{}", endpoint.id());
        lookup.add_endpoint_info(endpoint_addr.clone());

        let mut builder = iroh::protocol::Router::builder(endpoint);
        for (kind, handler) in config.mounts {
            builder = builder.accept(kind.alpn(), handler);
        }
        let router = builder.spawn();
        debug_assert!(!mounted_protocols.is_empty());
        debug_assert_eq!(mounted_protocols.len(), mounted_alpns.len());
        Ok(Self {
            router,
            endpoint_addr,
            bound_endpoint_id,
            mounted_protocols,
            mounted_alpns,
            gossip_plaintext_peer_data_suppressed: config.gossip_plaintext_peer_data_suppressed,
        })
    }

    #[must_use]
    pub fn endpoint_addr(&self) -> &iroh::EndpointAddr {
        &self.endpoint_addr
    }

    #[must_use]
    pub fn bound_endpoint_id(&self) -> &str {
        &self.bound_endpoint_id
    }

    #[must_use]
    pub fn mounted_alpns(&self) -> &[Vec<u8>] {
        &self.mounted_alpns
    }

    #[must_use]
    pub fn is_protocol_mounted(&self, kind: DaemonProtocolKind) -> bool {
        self.mounted_protocols.contains(&kind)
    }

    #[must_use]
    pub const fn gossip_plaintext_peer_data_suppressed(&self) -> bool {
        self.gossip_plaintext_peer_data_suppressed
    }

    pub async fn shutdown(self) -> crate::failures::Result<()> {
        self.router.shutdown().await.map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("continuous daemon router shutdown failed: {error}"))
        })
    }
}

/// Boundary entrypoint opening `state_root` once and binding [`ContinuousDaemonRouter`].
pub async fn bind_continuous_daemon_router(
    state_root: &std::path::Path,
    bind_addr: Option<std::net::SocketAddr>,
    config: ContinuousRouterConfig,
) -> crate::failures::Result<ContinuousDaemonRouter> {
    super::super::store::storage::validate_state_root(state_root)?;
    let root = crate::node_state::DirectoryRoot::open_existing(state_root)?;
    ContinuousDaemonRouter::bind_with_root(&root, bind_addr, config).await
}
