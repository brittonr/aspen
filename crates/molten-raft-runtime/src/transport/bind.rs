//! Bind configuration and Iroh QUIC endpoint + peer egress/ingress bootstrapping for
//! [`super::IrohRaftTransport`].

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use tokio::sync::mpsc;

use super::CONTROL_CHANNEL_CAPACITY;
use super::INGRESS_CHANNEL_CAPACITY;
use super::IrohRaftTransport;
use super::MESH_POOL_ALPN;
use super::MeshRelayPolicy;
use super::PeerConnectionPool;
use super::PeerPoolLimits;
use super::RAFT_RUNTIME_ALPN;
use super::TransportCounters;
use super::endpoint::PeerHandle;
use super::io::ControlSenderConfig;
use super::io::IngressLoopConfig;
use super::io::LatestSnapshotSlot;
use super::io::SnapshotSenderConfig;
use super::io::spawn_control_sender;
use super::io::spawn_ingress_loop;
use super::io::spawn_snapshot_sender;
use crate::node::RuntimeError;
use crate::wire::ClusterKey;
use crate::wire::RuntimeFrame;

/// Explicit bind configuration for [`IrohRaftTransport::bind_with_relay_policy`].
#[derive(Clone, Debug)]
pub struct RaftTransportBindConfig<'a> {
    pub node_id: &'a str,
    pub bind_addr: SocketAddr,
    pub peer_addrs: &'a BTreeMap<String, SocketAddr>,
    pub key: ClusterKey,
    pub relay_policy: &'a MeshRelayPolicy,
    pub pool_limits: PeerPoolLimits,
    pub isolated: Arc<AtomicBool>,
    pub shutdown: Arc<AtomicBool>,
}

/// Explicit direct-QUIC bind configuration for [`IrohRaftTransport::bind`].
#[derive(Clone, Debug)]
pub struct DirectQuicConfig<'a> {
    pub node_id: &'a str,
    pub bind_addr: SocketAddr,
    pub peer_addrs: &'a BTreeMap<String, SocketAddr>,
    pub key: ClusterKey,
    pub isolated: Arc<AtomicBool>,
    pub shutdown: Arc<AtomicBool>,
}

impl IrohRaftTransport {
    /// Bind the local Iroh QUIC endpoint with direct-QUIC fast-path (`MeshRelayPolicy::Disabled`)
    /// and spawn ingress + per-peer pooled egress tasks.
    pub async fn bind(config: DirectQuicConfig<'_>) -> Result<(Self, mpsc::Receiver<RuntimeFrame>), RuntimeError> {
        Self::bind_with_relay_policy(RaftTransportBindConfig {
            node_id: config.node_id,
            bind_addr: config.bind_addr,
            peer_addrs: config.peer_addrs,
            key: config.key,
            relay_policy: &MeshRelayPolicy::Disabled,
            pool_limits: PeerPoolLimits::default(),
            isolated: config.isolated,
            shutdown: config.shutdown,
        })
        .await
    }

    /// Bind the local Iroh QUIC endpoint with an explicit validated [`MeshRelayPolicy`] and
    /// bounded [`PeerPoolLimits`].
    pub async fn bind_with_relay_policy(
        config: RaftTransportBindConfig<'_>,
    ) -> Result<(Self, mpsc::Receiver<RuntimeFrame>), RuntimeError> {
        let RaftTransportBindConfig {
            node_id,
            bind_addr,
            peer_addrs,
            key,
            relay_policy,
            pool_limits,
            isolated,
            shutdown,
        } = config;
        pool_limits.validate()?;
        let validated_relays = relay_policy.validate()?;
        let relay_mode = relay_policy.to_iroh_relay_mode()?;
        let idle = pool_limits
            .idle_timeout
            .try_into()
            .map_err(|err| RuntimeError::Config(format!("invalid pool idle timeout: {err}")))?;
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
            .map_err(|error| RuntimeError::Transport(format!("configure iroh bind_addr: {error}")))?
            .secret_key(secret_key)
            .transport_config(transport_cfg)
            .alpns(vec![MESH_POOL_ALPN.to_vec(), RAFT_RUNTIME_ALPN.to_vec()])
            .bind()
            .await
            .map_err(|error| RuntimeError::Transport(format!("bind iroh endpoint: {error}")))?;

        let local_addr = endpoint.bound_sockets().into_iter().next().unwrap_or(bind_addr);

        const MAX_RAFT_TRANSPORT_PEERS: usize = 64;
        if peer_addrs.len() > MAX_RAFT_TRANSPORT_PEERS {
            return Err(RuntimeError::Transport(format!(
                "raft transport peer count exceeds maximum: {} > {MAX_RAFT_TRANSPORT_PEERS}",
                peer_addrs.len()
            )));
        }

        let counters = Arc::new(TransportCounters::default());
        let pool = Arc::new(PeerConnectionPool::new(pool_limits, Arc::clone(&counters))?);
        let mut allowed_sender_entries: Vec<(iroh::EndpointId, String)> = Vec::with_capacity(peer_addrs.len());
        let mut peer_entries: Vec<(String, PeerHandle)> = Vec::with_capacity(peer_addrs.len());
        let mut tasks: Vec<tokio::task::JoinHandle<()>> =
            Vec::with_capacity(peer_addrs.len().saturating_mul(2).saturating_add(1));

        for (peer_id, peer_socket) in peer_addrs {
            if peer_id == node_id {
                continue;
            }
            let remote_id = key.derive_iroh_endpoint_id(peer_id);
            allowed_sender_entries.push((remote_id, peer_id.clone()));

            let (control_tx, control_rx) = mpsc::channel::<Vec<u8>>(CONTROL_CHANNEL_CAPACITY);
            let snapshot_slot = Arc::new(LatestSnapshotSlot::default());

            let mut transport_addrs = Vec::with_capacity(validated_relays.len().saturating_add(1));
            transport_addrs.push(iroh::TransportAddr::Ip(*peer_socket));
            for relay_url in &validated_relays {
                transport_addrs.push(iroh::TransportAddr::Relay(relay_url.clone()));
            }
            let peer_addr = iroh::EndpointAddr::from_parts(remote_id, transport_addrs);

            tasks.push(spawn_control_sender(ControlSenderConfig {
                endpoint: endpoint.clone(),
                pool: Arc::clone(&pool),
                peer_addr: peer_addr.clone(),
                rx: control_rx,
                isolated: Arc::clone(&isolated),
                shutdown: Arc::clone(&shutdown),
            }));
            tasks.push(spawn_snapshot_sender(SnapshotSenderConfig {
                endpoint: endpoint.clone(),
                pool: Arc::clone(&pool),
                peer_addr: peer_addr.clone(),
                slot: Arc::clone(&snapshot_slot),
                counters: Arc::clone(&counters),
                isolated: Arc::clone(&isolated),
                shutdown: Arc::clone(&shutdown),
            }));

            peer_entries.push((peer_id.clone(), PeerHandle {
                endpoint_addr: peer_addr,
                control_tx,
                snapshot_slot,
            }));
        }
        let allowed_senders: BTreeMap<iroh::EndpointId, String> = allowed_sender_entries.into_iter().collect();
        let peers: BTreeMap<String, PeerHandle> = peer_entries.into_iter().collect();

        let (ingress_tx, ingress_rx) = mpsc::channel::<RuntimeFrame>(INGRESS_CHANNEL_CAPACITY);
        tasks.push(spawn_ingress_loop(IngressLoopConfig {
            endpoint: endpoint.clone(),
            local_node_id: node_id.to_owned(),
            key: key.clone(),
            allowed_senders: Arc::new(allowed_senders),
            ingress_tx,
            counters: Arc::clone(&counters),
            isolated: Arc::clone(&isolated),
            shutdown: Arc::clone(&shutdown),
        }));

        Ok((
            Self {
                endpoint,
                local_addr,
                key,
                relay_policy: relay_policy.clone(),
                pool,
                peers,
                counters,
                isolated,
                shutdown,
                tasks,
            },
            ingress_rx,
        ))
    }
}
