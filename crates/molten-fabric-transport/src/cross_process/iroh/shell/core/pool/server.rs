use super::super::*;

/// Persistent multiplexed QUIC server endpoint serving `molten/mesh-pool/2` with compact digest
/// ACKs.
pub struct MeshPoolServer {
    endpoint: iroh::Endpoint,
    local_addr: std::net::SocketAddr,
    config: super::options::MeshPoolConfig,
    accepted_connections: std::sync::Arc<std::sync::atomic::AtomicU64>,
    frames_acked: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl std::fmt::Debug for MeshPoolServer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MeshPoolServer")
            .field("local_addr", &self.local_addr)
            .field("relay_policy", &self.config.relay_policy)
            .finish()
    }
}

impl MeshPoolServer {
    /// Bind a persistent pooled server endpoint accepting `molten/mesh-pool/2`.
    pub async fn bind(
        bind_addr: std::net::SocketAddr,
        capability: EndpointCapability,
        config: super::options::MeshPoolConfig,
    ) -> molten_node_host::error::Result<Self> {
        config.validate()?;
        if !capability.permits_listener_bind(bind_addr) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool server requires an explicit loopback bind or its admitted unicast bind",
            ));
        }
        let endpoint = super::options::bind_pooled_endpoint(bind_addr, capability, &config, true).await?;
        let local_addr = endpoint.bound_sockets().into_iter().next().unwrap_or(bind_addr);
        Ok(Self {
            endpoint,
            local_addr,
            config,
            accepted_connections: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            frames_acked: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
        })
    }

    #[must_use]
    pub const fn local_addr(&self) -> std::net::SocketAddr {
        self.local_addr
    }

    #[must_use]
    pub fn endpoint_id(&self) -> iroh::EndpointId {
        self.endpoint.id()
    }

    #[must_use]
    pub fn target(&self) -> super::options::MeshPeerTarget {
        super::options::MeshPeerTarget {
            endpoint_id: self.endpoint.id(),
            direct_addr: self.local_addr,
            relay_urls: self.config.relay_policy.relay_urls().to_vec(),
        }
    }

    #[must_use]
    pub fn accepted_connections(&self) -> u64 {
        self.accepted_connections.load(std::sync::atomic::Ordering::Relaxed)
    }

    #[must_use]
    pub fn frames_acked(&self) -> u64 {
        self.frames_acked.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Accept one persistent connection and serve up to `max_frames` multiplexed bidirectional
    /// streams on it, returning compact 32-byte BLAKE3 digest ACKs (never echoing full payloads).
    /// Returns the received frames in arrival order.
    pub async fn serve_one_connection(
        &self,
        expected_client_id: iroh::EndpointId,
        max_frames: u64,
        timeout: std::time::Duration,
    ) -> molten_node_host::error::Result<Vec<Vec<u8>>> {
        let incoming = tokio::time::timeout(timeout, self.endpoint.accept())
            .await
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("mesh pool server accept timed out"))?
            .ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness("mesh pool server closed before accept")
            })?;
        let connection = tokio::time::timeout(timeout, incoming)
            .await
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("mesh pool server handshake timed out"))?
            .map_err(error)?;
        if connection.remote_id() != expected_client_id {
            connection.close(IROH_REFUSED_CLOSE_CODE.into(), UNADMITTED_PEER_CLOSE_REASON);
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool server refused unadmitted client endpoint",
            ));
        }
        self.accepted_connections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        let initial_cap = usize::try_from(max_frames.min(128)).unwrap_or(128);
        let mut received_frames = Vec::with_capacity(initial_cap);
        for _ in 0..max_frames {
            let (mut send, mut receive) = match tokio::time::timeout(timeout, connection.accept_bi()).await {
                Ok(Ok(pair)) => pair,
                Ok(Err(_closed)) => break,
                Err(_) => break,
            };
            let payload = read_bounded_frame(&mut receive, self.config.max_frame_bytes, self.config.io_timeout).await?;
            let compact_ack = compute_compact_digest_ack(&payload);
            write_bounded_frame(&mut send, &compact_ack, COMPACT_DIGEST_ACK_BYTES as u64, self.config.io_timeout)
                .await?;
            self.frames_acked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            received_frames.push(payload);
        }
        // Wait for the client to finish reading the final ACK and close or rotate the connection
        // so dropping `connection` never aborts an in-flight ACK stream.
        match tokio::time::timeout(timeout, connection.closed()).await {
            Ok(_close_reason) => {}
            Err(_elapsed) => {
                connection.close(0_u32.into(), b"serve-complete-timeout");
            }
        }
        debug_assert_eq!(connection.remote_id(), expected_client_id);
        debug_assert!(received_frames.len() as u64 <= max_frames);
        Ok(received_frames)
    }

    /// Drop/close all active connections by closing this server endpoint gracefully.
    pub async fn close(self) {
        self.endpoint.close().await;
    }
}
