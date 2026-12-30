//! Iroh QUIC transport adapter (`feature = "iroh-relay"`).

/// Bound peer endpoint address carrying an Ed25519 public key and Iroh transport addresses.
#[derive(Clone, Debug)]
pub(in crate::network) struct PeerEndpointAddr {
    pub(in crate::network) id: iroh_base::PublicKey,
    inner: iroh::EndpointAddr,
}

/// Bound local QUIC endpoint backed by `iroh::Endpoint`.
#[derive(Clone)]
pub(in crate::network) struct QuicEndpoint {
    inner: iroh::Endpoint,
}

pub(in crate::network) struct QuicIncoming {
    inner: iroh::endpoint::Incoming,
}

#[derive(Clone)]
pub(in crate::network) struct QuicConnection {
    inner: iroh::endpoint::Connection,
}

pub(in crate::network) struct QuicSendStream {
    inner: iroh::endpoint::SendStream,
}

pub(in crate::network) struct QuicRecvStream {
    inner: iroh::endpoint::RecvStream,
}

pub(in crate::network) struct BoundQuicSetup {
    pub(in crate::network) endpoint: QuicEndpoint,
    pub(in crate::network) local_addr: std::net::SocketAddr,
    pub(in crate::network) peer_endpoints: std::collections::BTreeMap<String, PeerEndpointAddr>,
}

pub(in crate::network) async fn bind_endpoint(
    node_id: &str,
    bind_addr: std::net::SocketAddr,
    peer_addrs: &std::collections::BTreeMap<String, std::net::SocketAddr>,
    key: &crate::protocol::ClusterKey,
    relay_policy: &crate::network::MeshRelayPolicy,
    pool_limits: crate::network::PeerPoolLimits,
) -> Result<BoundQuicSetup, crate::member::RuntimeError> {
    let validated_relays = relay_policy.validate()?;
    let relay_mode = relay_policy.to_iroh_relay_mode()?;
    let idle = pool_limits
        .idle_timeout
        .try_into()
        .map_err(|err| crate::member::RuntimeError::Config(format!("invalid pool idle timeout: {err}")))?;
    let transport_cfg = iroh::endpoint::QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(pool_limits.max_concurrent_bidi_streams.into())
        .max_concurrent_uni_streams(pool_limits.max_concurrent_uni_streams.into())
        .max_idle_timeout(Some(idle))
        .build();

    let secret_key = key.derive_iroh_secret_key(node_id);
    let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(relay_mode)
        .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
        .clear_ip_transports()
        .bind_addr(bind_addr)
        .map_err(|error| crate::member::RuntimeError::Transport(format!("configure iroh bind_addr: {error}")))?
        .secret_key(secret_key)
        .transport_config(transport_cfg)
        .alpns(vec![
            crate::network::MESH_POOL_ALPN.to_vec(),
            crate::network::RAFT_RUNTIME_ALPN.to_vec(),
        ])
        .bind()
        .await
        .map_err(|error| crate::member::RuntimeError::Transport(format!("bind iroh endpoint: {error}")))?;

    let local_addr = endpoint.bound_sockets().into_iter().next().unwrap_or(bind_addr);

    let mut peer_endpoints = std::collections::BTreeMap::new();
    for (peer_id, peer_socket) in peer_addrs {
        if peer_id == node_id {
            continue;
        }
        let remote_id = key.derive_iroh_endpoint_id(peer_id);
        let mut transport_addrs = Vec::with_capacity(validated_relays.len().saturating_add(1));
        transport_addrs.push(iroh::TransportAddr::Ip(*peer_socket));
        for relay_url in &validated_relays {
            transport_addrs.push(iroh::TransportAddr::Relay(relay_url.clone()));
        }
        let inner = iroh::EndpointAddr::from_parts(remote_id, transport_addrs);
        peer_endpoints.insert(peer_id.clone(), PeerEndpointAddr { id: remote_id, inner });
    }

    Ok(BoundQuicSetup {
        endpoint: QuicEndpoint { inner: endpoint },
        local_addr,
        peer_endpoints,
    })
}

impl QuicEndpoint {
    pub(in crate::network) async fn connect(
        &self,
        peer: &PeerEndpointAddr,
        alpn: &[u8],
    ) -> Result<QuicConnection, crate::member::RuntimeError> {
        let conn = self
            .inner
            .connect(peer.inner.clone(), alpn)
            .await
            .map_err(|err| crate::member::RuntimeError::Transport(format!("dial peer failed: {err}")))?;
        Ok(QuicConnection { inner: conn })
    }

    pub(in crate::network) async fn accept(&self) -> Option<QuicIncoming> {
        self.inner.accept().await.map(|inner| QuicIncoming { inner })
    }

    pub(in crate::network) async fn begin_close(&self) {
        self.inner.close().await;
    }

    pub(in crate::network) async fn finish_close(self) {
        drop(self.inner);
    }
}

impl QuicIncoming {
    pub(in crate::network) async fn accept(self) -> Result<QuicConnection, crate::member::RuntimeError> {
        let conn = self
            .inner
            .await
            .map_err(|err| crate::member::RuntimeError::Transport(format!("accept incoming peer: {err}")))?;
        Ok(QuicConnection { inner: conn })
    }
}

impl QuicConnection {
    pub(in crate::network) fn remote_id(&self) -> Option<iroh_base::PublicKey> {
        Some(self.inner.remote_id())
    }

    pub(in crate::network) fn stable_id(&self) -> usize {
        self.inner.stable_id()
    }

    pub(in crate::network) fn is_closed(&self) -> bool {
        self.inner.close_reason().is_some()
    }

    pub(in crate::network) fn close(&self, code: u8, reason: &[u8]) {
        self.inner.close(code.into(), reason);
    }

    pub(in crate::network) async fn open_uni(&self) -> Result<QuicSendStream, String> {
        self.inner.open_uni().await.map(|inner| QuicSendStream { inner }).map_err(|err| err.to_string())
    }

    pub(in crate::network) async fn open_bi(&self) -> Result<(QuicSendStream, QuicRecvStream), String> {
        self.inner
            .open_bi()
            .await
            .map(|(send, recv)| (QuicSendStream { inner: send }, QuicRecvStream { inner: recv }))
            .map_err(|err| err.to_string())
    }

    pub(in crate::network) async fn accept_uni(&self) -> Result<QuicRecvStream, String> {
        self.inner.accept_uni().await.map(|inner| QuicRecvStream { inner }).map_err(|err| err.to_string())
    }

    pub(in crate::network) async fn accept_bi(&self) -> Result<(QuicSendStream, QuicRecvStream), String> {
        self.inner
            .accept_bi()
            .await
            .map(|(send, recv)| (QuicSendStream { inner: send }, QuicRecvStream { inner: recv }))
            .map_err(|err| err.to_string())
    }
}

impl QuicSendStream {
    pub(in crate::network) async fn write_all(&mut self, buf: &[u8]) -> Result<(), ()> {
        self.inner.write_all(buf).await.map_err(|_| ())
    }

    pub(in crate::network) fn finish(&mut self) -> Result<(), ()> {
        self.inner.finish().map_err(|_| ())
    }
}

impl QuicRecvStream {
    pub(in crate::network) async fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), ()> {
        self.inner.read_exact(buf).await.map_err(|_| ())
    }
}
