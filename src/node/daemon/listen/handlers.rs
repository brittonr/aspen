//! Concrete protocol handlers mounted on [`super::router::ContinuousDaemonRouter`].
//!
//! Includes the authenticated `molten/mesh-pool/2` handler and the Aspen-scoped `/iroh-gossip/1`
//! handler whose `AspenGossipDriver` strictly suppresses plaintext `PeerData` and stock
//! `GossipAddressLookup`.

// r[impl molten.node_runtime.event_driven_daemon_and_wal_recovery]

use iroh::protocol::ProtocolHandler;

/// Authenticated `molten/mesh-pool/2` protocol handler mounted on
/// [`super::router::ContinuousDaemonRouter`].
#[derive(Debug, Clone)]
pub struct MeshPoolRouterHandler {
    admitted_peers: Option<std::sync::Arc<std::collections::BTreeSet<iroh::EndpointId>>>,
    accepted_connections: std::sync::Arc<std::sync::atomic::AtomicU64>,
    rejected_connections: std::sync::Arc<std::sync::atomic::AtomicU64>,
    wakeup: Option<std::sync::Arc<tokio::sync::Notify>>,
}

impl MeshPoolRouterHandler {
    /// Creates a mesh-pool handler admitting either all authenticated endpoints (`None`) or an
    /// explicit allowlist of peer `EndpointId`s (`Some(...)`).
    #[must_use]
    pub fn new(
        admitted_peers: Option<std::collections::BTreeSet<iroh::EndpointId>>,
        wakeup: Option<std::sync::Arc<tokio::sync::Notify>>,
    ) -> Self {
        Self {
            admitted_peers: admitted_peers.map(std::sync::Arc::new),
            accepted_connections: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            rejected_connections: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            wakeup,
        }
    }

    #[must_use]
    pub fn accepted_connections(&self) -> u64 {
        self.accepted_connections.load(std::sync::atomic::Ordering::SeqCst)
    }

    #[must_use]
    pub fn rejected_connections(&self) -> u64 {
        self.rejected_connections.load(std::sync::atomic::Ordering::SeqCst)
    }
}

async fn handle_ack_stream(
    connection: &iroh::endpoint::Connection,
    ack_payload: &[u8],
) -> std::result::Result<(), iroh::protocol::AcceptError> {
    let Ok((mut send, mut recv)) = connection.accept_bi().await else {
        return Ok(());
    };
    let _request = recv.read_to_end(64 * 1024).await.map_err(iroh::protocol::AcceptError::from_err)?;
    send.write_all(ack_payload).await.map_err(iroh::protocol::AcceptError::from_err)?;
    send.finish().map_err(iroh::protocol::AcceptError::from_err)?;
    match send.stopped().await {
        Ok(_reset_code) => Ok(()),
        Err(_closed) => Ok(()),
    }
}

impl ProtocolHandler for MeshPoolRouterHandler {
    async fn accept(
        &self,
        connection: iroh::endpoint::Connection,
    ) -> std::result::Result<(), iroh::protocol::AcceptError> {
        let remote_id = connection.remote_id();
        if let Some(allowed) = &self.admitted_peers
            && !allowed.contains(&remote_id)
        {
            self.rejected_connections.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            connection.close(iroh::endpoint::VarInt::from_u32(1), b"mesh-pool-peer-denied");
            return Ok(());
        }
        self.accepted_connections.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Some(notify) = &self.wakeup {
            notify.notify_one();
        }
        handle_ack_stream(&connection, b"molten-mesh-pool-v2-ack").await
    }
}

/// Aspen-scoped `/iroh-gossip/1` protocol handler enforcing plaintext `PeerData` suppression.
///
/// Never installs stock `GossipAddressLookup` and strictly configures `me_data: None`, suppressing
/// all plaintext `PeerData` address/relay propagation.
#[derive(Debug, Clone)]
pub struct AspenSuppressedGossipHandler {
    peer_key: crate::meshspace::federated::GossipPeerKey,
    suppressed_inbound_peer_data_events: std::sync::Arc<std::sync::atomic::AtomicU64>,
    outbound_messages_emitted: std::sync::Arc<std::sync::atomic::AtomicU64>,
    accepted_connections: std::sync::Arc<std::sync::atomic::AtomicU64>,
    wakeup: Option<std::sync::Arc<tokio::sync::Notify>>,
}

impl AspenSuppressedGossipHandler {
    /// Creates an Aspen-scoped `/iroh-gossip/1` handler with plaintext peer-data unconditionally
    /// suppressed.
    #[must_use]
    pub fn new(node_id: &str, wakeup: Option<std::sync::Arc<tokio::sync::Notify>>) -> Self {
        let peer_key = crate::meshspace::federated::peer_key_for_node(node_id);
        Self {
            peer_key,
            suppressed_inbound_peer_data_events: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            outbound_messages_emitted: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            accepted_connections: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            wakeup,
        }
    }

    /// Returns current plaintext `PeerData` suppression telemetry.
    pub fn suppression_stats(&self) -> crate::failures::Result<crate::meshspace::federated::PeerDataSuppressionStats> {
        Ok(crate::meshspace::federated::PeerDataSuppressionStats {
            suppressed_inbound_peer_data_events: self
                .suppressed_inbound_peer_data_events
                .load(std::sync::atomic::Ordering::SeqCst),
            outbound_messages_emitted: self.outbound_messages_emitted.load(std::sync::atomic::Ordering::SeqCst),
            local_peer_data_bytes_configured: 0,
        })
    }

    /// Explicitly refuses any attempt to inject plaintext `PeerData` into `/iroh-gossip/1`.
    pub fn reject_plaintext_peer_data(&self, bytes: &[u8]) -> crate::failures::Result<()> {
        let driver = crate::meshspace::federated::AspenGossipDriver::new(self.peer_key);
        driver.reject_plaintext_peer_data_update(bytes).map_err(|err| {
            crate::failures::Failure::invalid_harness(format!("plaintext gossip peer-data rejected: {err}"))
        })
    }

    #[must_use]
    pub fn accepted_connections(&self) -> u64 {
        self.accepted_connections.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl ProtocolHandler for AspenSuppressedGossipHandler {
    async fn accept(
        &self,
        connection: iroh::endpoint::Connection,
    ) -> std::result::Result<(), iroh::protocol::AcceptError> {
        self.accepted_connections.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Some(notify) = &self.wakeup {
            notify.notify_one();
        }
        handle_ack_stream(&connection, b"aspen-suppressed-gossip-v1-ack").await
    }
}
