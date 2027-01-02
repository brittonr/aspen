//! Bind configuration and Iroh QUIC endpoint + peer egress/ingress bootstrapping for
//! [`super::IrohPeerTransport`].

/// Explicit bind configuration for [`super::IrohPeerTransport::bind_with_relay_policy`].
#[derive(Clone, Debug)]
pub struct PeerTransportBindConfig<'a> {
    pub node_id: &'a str,
    pub bind_addr: std::net::SocketAddr,
    pub peer_addrs: &'a std::collections::BTreeMap<String, std::net::SocketAddr>,
    pub key: crate::protocol::ClusterKey,
    pub relay_policy: &'a super::MeshRelayPolicy,
    pub pool_limits: super::PeerPoolLimits,
    pub isolated: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Explicit direct-QUIC bind configuration for [`super::IrohPeerTransport::bind`].
#[derive(Clone, Debug)]
pub struct DirectQuicConfig<'a> {
    pub node_id: &'a str,
    pub bind_addr: std::net::SocketAddr,
    pub peer_addrs: &'a std::collections::BTreeMap<String, std::net::SocketAddr>,
    pub key: crate::protocol::ClusterKey,
    pub isolated: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl super::IrohPeerTransport {
    /// Bind the local Iroh QUIC endpoint with direct-QUIC fast-path (`MeshRelayPolicy::Disabled`)
    /// and spawn ingress + per-peer pooled egress tasks.
    pub async fn bind(
        config: DirectQuicConfig<'_>,
    ) -> Result<(Self, tokio::sync::mpsc::Receiver<crate::protocol::WireFrame>), crate::member::NodeError> {
        Self::bind_with_relay_policy(PeerTransportBindConfig {
            node_id: config.node_id,
            bind_addr: config.bind_addr,
            peer_addrs: config.peer_addrs,
            key: config.key,
            relay_policy: &super::MeshRelayPolicy::Disabled,
            pool_limits: super::PeerPoolLimits::default(),
            isolated: config.isolated,
            shutdown: config.shutdown,
        })
        .await
    }

    /// Bind the local Iroh QUIC endpoint with an explicit validated [`super::MeshRelayPolicy`] and
    /// bounded [`super::PeerPoolLimits`].
    pub async fn bind_with_relay_policy(
        config: PeerTransportBindConfig<'_>,
    ) -> Result<(Self, tokio::sync::mpsc::Receiver<crate::protocol::WireFrame>), crate::member::NodeError> {
        config.pool_limits.validate()?;
        const MAX_RAFT_TRANSPORT_PEERS: usize = 64;
        if config.peer_addrs.len() > MAX_RAFT_TRANSPORT_PEERS {
            return Err(crate::member::NodeError::Transport(format!(
                "raft transport peer count exceeds maximum: {} > {MAX_RAFT_TRANSPORT_PEERS}",
                config.peer_addrs.len()
            )));
        }

        let super::driver::BoundQuicSetup {
            endpoint,
            local_addr,
            peer_endpoints,
        } = super::driver::bind_endpoint(super::driver::BindEndpointRequest {
            node_id: config.node_id,
            bind_addr: config.bind_addr,
            peer_addrs: config.peer_addrs,
            key: &config.key,
            relay_policy: config.relay_policy,
            pool_limits: config.pool_limits,
        })
        .await?;

        let counters = std::sync::Arc::new(super::TransportCounters::default());
        let pool =
            std::sync::Arc::new(super::PeerConnectionPool::new(config.pool_limits, std::sync::Arc::clone(&counters))?);
        let (allowed_senders, peers, mut tasks) = spawn_peer_senders(PeerSenderSpawnSpec {
            endpoint: &endpoint,
            pool: &pool,
            peer_endpoints,
            counters: &counters,
            isolated: &config.isolated,
            shutdown: &config.shutdown,
        });

        let (ingress_tx, ingress_rx) =
            tokio::sync::mpsc::channel::<crate::protocol::WireFrame>(super::INGRESS_CHANNEL_CAPACITY);
        tasks.push(super::io::spawn_ingress_loop(super::io::IngressLoopConfig {
            endpoint: endpoint.clone(),
            local_node_id: config.node_id.to_owned(),
            key: config.key.clone(),
            allowed_senders: std::sync::Arc::new(allowed_senders),
            ingress_tx,
            counters: std::sync::Arc::clone(&counters),
            isolated: std::sync::Arc::clone(&config.isolated),
            shutdown: std::sync::Arc::clone(&config.shutdown),
        }));

        debug_assert!(config.peer_addrs.len() <= MAX_RAFT_TRANSPORT_PEERS);
        debug_assert!(local_addr.port() > 0);
        Ok((
            Self {
                endpoint,
                local_addr,
                key: config.key,
                relay_policy: config.relay_policy.clone(),
                pool,
                peers,
                counters,
                isolated: config.isolated,
                shutdown: config.shutdown,
                tasks,
            },
            ingress_rx,
        ))
    }
}

type PeerSenderSetup = (
    std::collections::BTreeMap<iroh_base::PublicKey, String>,
    std::collections::BTreeMap<String, super::endpoint::PeerHandle>,
    Vec<tokio::task::JoinHandle<()>>,
);

struct PeerSenderSpawnSpec<'a> {
    endpoint: &'a super::driver::QuicEndpoint,
    pool: &'a std::sync::Arc<super::PeerConnectionPool>,
    peer_endpoints: std::collections::BTreeMap<String, super::driver::PeerEndpointAddr>,
    counters: &'a std::sync::Arc<super::TransportCounters>,
    isolated: &'a std::sync::Arc<std::sync::atomic::AtomicBool>,
    shutdown: &'a std::sync::Arc<std::sync::atomic::AtomicBool>,
}

fn spawn_peer_senders(spec: PeerSenderSpawnSpec<'_>) -> PeerSenderSetup {
    let PeerSenderSpawnSpec {
        endpoint,
        pool,
        peer_endpoints,
        counters,
        isolated,
        shutdown,
    } = spec;
    let mut allowed_sender_entries: Vec<(iroh_base::PublicKey, String)> = Vec::with_capacity(peer_endpoints.len());
    let mut peer_entries: Vec<(String, super::endpoint::PeerHandle)> = Vec::with_capacity(peer_endpoints.len());
    let mut tasks: Vec<tokio::task::JoinHandle<()>> =
        Vec::with_capacity(peer_endpoints.len().saturating_mul(2).saturating_add(1));

    for (peer_id, peer_addr) in peer_endpoints {
        allowed_sender_entries.push((peer_addr.id, peer_id.clone()));

        let (control_tx, control_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(super::CONTROL_CHANNEL_CAPACITY);
        let snapshot_slot = std::sync::Arc::new(super::io::LatestSnapshotSlot::default());

        tasks.push(super::io::spawn_control_sender(super::io::ControlSenderConfig {
            endpoint: endpoint.clone(),
            pool: std::sync::Arc::clone(pool),
            peer_addr: peer_addr.clone(),
            rx: control_rx,
            isolated: std::sync::Arc::clone(isolated),
            shutdown: std::sync::Arc::clone(shutdown),
        }));
        tasks.push(super::io::spawn_snapshot_sender(super::io::SnapshotSenderConfig {
            endpoint: endpoint.clone(),
            pool: std::sync::Arc::clone(pool),
            peer_addr: peer_addr.clone(),
            slot: std::sync::Arc::clone(&snapshot_slot),
            counters: std::sync::Arc::clone(counters),
            isolated: std::sync::Arc::clone(isolated),
            shutdown: std::sync::Arc::clone(shutdown),
        }));

        peer_entries.push((peer_id, super::endpoint::PeerHandle {
            endpoint_addr: peer_addr,
            control_tx,
            snapshot_slot,
        }));
    }
    debug_assert_eq!(allowed_sender_entries.len(), peer_entries.len());
    debug_assert_eq!(tasks.len(), peer_entries.len().saturating_mul(2));
    (allowed_sender_entries.into_iter().collect(), peer_entries.into_iter().collect(), tasks)
}
