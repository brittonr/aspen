//! Configuration, target, and receipt types for [`super::hub::IrohPeerMesh`].

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]
// r[impl molten.fabric_transport.bounded_concurrent_ingress]

use super::*;

/// Configuration for a shared-runtime [`IrohPeerMesh`] instance (`molten/mesh-pool/2`).
#[derive(Debug, Clone)]
pub struct PeerPoolConfig {
    pub bounds: MeshPoolBounds,
    pub initial_generation: MeshGeneration,
    pub profile_mode: ProfileMode,
    pub max_ingress_connections: PeerPoolCapacity,
    pub max_ingress_inflight_ops: InflightFrameLimit,
    pub max_per_peer_inflight_ops: u32,
    pub connect_timeout: std::time::Duration,
    pub io_timeout: std::time::Duration,
}

/// Target peer address for outbound multiplexed sends on [`IrohPeerMesh`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PeerTargetAddr {
    Explicit(iroh::EndpointAddr),
    ResolveById(iroh::EndpointId),
}

impl PeerTargetAddr {
    pub const fn endpoint_id(&self) -> iroh::EndpointId {
        match self {
            Self::Explicit(addr) => addr.id,
            Self::ResolveById(id) => *id,
        }
    }
}

/// Receipt returned by [`IrohPeerMesh::send_request`] containing the pure-core compact ACK verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendReceipt {
    pub stream_id: MeshStreamId,
    pub sequence: MeshFrameSequence,
    pub generation: MeshGeneration,
    pub payload_digest: AckDigest,
    pub verdict: CompactAckVerdict,
    pub is_connection_reused: bool,
}

/// Receipt returned by [`IrohPeerMesh::send_heartbeat`], proving zero consensus quorum credit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeartbeatReceipt {
    pub generation: MeshGeneration,
    pub sequence: MeshFrameSequence,
    pub quorum_verdict: QuorumCreditVerdict,
}

/// Snapshot of pool counters and pure-core state bounds for observability and verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSnapshot {
    pub active_generation: MeshGeneration,
    pub pooled_connections: u32,
    pub pending_ack_streams: u32,
    pub handshakes_completed: u64,
    pub pool_hits: u64,
    pub evicted_count: u64,
    pub drained_count: u64,
}
