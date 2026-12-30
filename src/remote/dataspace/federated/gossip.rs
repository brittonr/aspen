//! Aspen-scoped `/iroh-gossip/1` driver over pure IO-less `iroh_gossip::proto::topic::State`.
//!
//! Strictly initializes `me_data: None`, never calls `InEvent::UpdatePeerData`, and suppresses
//! every `OutEvent::PeerData` so HyParView/PlumTree gossip NEVER carries plaintext `EndpointAddr`
//! or relay URLs outside C1's per-recipient-scope `EncryptedSignedHintLookup`.
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use std::time::Duration;
use std::time::Instant;

use bytes::Bytes;
use iroh_gossip::proto::Scope;
use iroh_gossip::proto::topic;

use super::frame::*;

/// Exact wire ALPN constant for Aspen-scoped `/iroh-gossip/1`.
pub const FEDERATED_GOSSIP_ALPN: &[u8] = iroh_gossip::ALPN;

/// Compact deterministic 32-byte peer identity used inside `iroh_gossip::proto::topic::State`.
pub type GossipPeerKey = [u8; 32];

/// Derives a deterministic [`GossipPeerKey`] from a logical node identifier.
pub fn peer_key_for_node(node_id: &str) -> GossipPeerKey {
    let mut hasher = blake3::Hasher::new_derive_key("molten.federated_dataspace.gossip_peer_key.v1");
    hasher.update(node_id.as_bytes());
    *hasher.finalize().as_bytes()
}

/// Telemetry counters proving plaintext `PeerData` suppression in `/iroh-gossip/1`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PeerDataSuppressionStats {
    pub suppressed_inbound_peer_data_events: u64,
    pub outbound_messages_emitted: u64,
    pub local_peer_data_bytes_configured: usize,
}

/// Outbound network/application actions emitted by [`AspenGossipDriver`].
#[derive(Debug, Clone)]
pub enum GossipOutboundAction {
    SendWireMessage {
        to: GossipPeerKey,
        message: topic::Message<GossipPeerKey>,
    },
    ScheduleTimer {
        delay: Duration,
        timer: topic::Timer<GossipPeerKey>,
    },
    DisconnectPeer(GossipPeerKey),
    NeighborUp(GossipPeerKey),
    NeighborDown(GossipPeerKey),
    DeliverFrame {
        delivered_from: GossipPeerKey,
        payload_bytes: Vec<u8>,
    },
}

/// Inbound events injected into [`AspenGossipDriver`].
#[derive(Debug, Clone)]
pub enum GossipInboundAction {
    RecvWireMessage {
        from: GossipPeerKey,
        message: topic::Message<GossipPeerKey>,
    },
    TimerExpired(topic::Timer<GossipPeerKey>),
    PeerDisconnected(GossipPeerKey),
}

type TopicStepFn = Box<dyn FnMut(topic::InEvent<GossipPeerKey>, Instant) -> Vec<topic::OutEvent<GossipPeerKey>>>;

/// Aspen-scoped `/iroh-gossip/1` protocol driver wrapping `iroh_gossip::proto::topic::State` with
/// `me_data: None` and unconditional `OutEvent::PeerData` suppression.
pub struct AspenGossipDriver {
    me: GossipPeerKey,
    step_topic: TopicStepFn,
    stats: PeerDataSuppressionStats,
}

impl std::fmt::Debug for AspenGossipDriver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AspenGossipDriver").field("me", &self.me).field("stats", &self.stats).finish()
    }
}

impl AspenGossipDriver {
    /// Creates an Aspen-scoped gossip driver with `me_data: None` (zero peer address data).
    pub fn new(me: GossipPeerKey) -> Self {
        let config = topic::Config {
            membership: iroh_gossip::proto::HyparviewConfig {
                active_view_capacity: 5,
                passive_view_capacity: 30,
                active_random_walk_length: iroh_gossip::proto::Ttl(6),
                passive_random_walk_length: iroh_gossip::proto::Ttl(3),
                shuffle_random_walk_length: iroh_gossip::proto::Ttl(6),
                shuffle_active_view_count: 3,
                shuffle_passive_view_count: 4,
                shuffle_interval: Duration::from_secs(60),
                neighbor_request_timeout: Duration::from_secs(3),
            },
            broadcast: iroh_gossip::proto::PlumtreeConfig {
                graft_timeout_1: Duration::from_millis(80),
                graft_timeout_2: Duration::from_millis(40),
                dispatch_timeout: Duration::from_millis(5),
                optimization_threshold: iroh_gossip::proto::Round::from(7),
                message_cache_retention: Duration::from_secs(30),
                message_id_retention: Duration::from_secs(90),
                cache_evict_interval: Duration::from_secs(1),
            },
            max_message_size: MAX_FEDERATED_FRAME_BYTES.saturating_add(1_024),
        };
        let mut topic_state = topic::State::new(me, None, config);
        let step_topic: TopicStepFn = Box::new(move |input, now| topic_state.handle(input, now.into()).collect());
        Self {
            me,
            step_topic,
            stats: PeerDataSuppressionStats {
                suppressed_inbound_peer_data_events: 0,
                outbound_messages_emitted: 0,
                local_peer_data_bytes_configured: 0,
            },
        }
    }

    pub const fn me(&self) -> GossipPeerKey {
        self.me
    }

    pub const fn suppression_stats(&self) -> PeerDataSuppressionStats {
        self.stats
    }

    /// Joins the federated dataspace gossip swarm with bootstrap peer keys (never exchanging
    /// plaintext `EndpointAddr` or relay URLs in `PeerData`).
    pub fn join(&mut self, peers: Vec<GossipPeerKey>, now: Instant) -> Vec<GossipOutboundAction> {
        self.drive(topic::InEvent::Command(topic::Command::Join(peers)), now)
    }

    /// Broadcasts an encoded [`FederatedGossipFrame`] across the PlumTree gossip overlay.
    pub fn broadcast_frame(
        &mut self,
        frame: &FederatedGossipFrame,
        now: Instant,
    ) -> Result<Vec<GossipOutboundAction>, FederatedShellError> {
        let payload = encode_frame(frame)?;
        let cmd = topic::Command::Broadcast(Bytes::from(payload), Scope::Swarm);
        Ok(self.drive(topic::InEvent::Command(cmd), now))
    }

    /// Explicitly rejects any attempt to inject plaintext `PeerData` (addresses or relay URLs)
    /// into `/iroh-gossip/1`.
    pub fn reject_plaintext_peer_data_update(&self, attempted_bytes: &[u8]) -> Result<(), FederatedShellError> {
        Err(FederatedShellError::PlaintextAddressForbidden {
            detail: format!(
                "refused to publish {} bytes of PeerData over /iroh-gossip/1; use C1 EncryptedSignedHintLookup",
                attempted_bytes.len()
            ),
        })
    }

    /// Injects one inbound wire message, timer firing, or disconnect into `iroh_gossip::proto`.
    pub fn handle_inbound(&mut self, event: GossipInboundAction, now: Instant) -> Vec<GossipOutboundAction> {
        let proto_in = match event {
            GossipInboundAction::RecvWireMessage { from, message } => topic::InEvent::RecvMessage(from, message),
            GossipInboundAction::TimerExpired(timer) => topic::InEvent::TimerExpired(timer),
            GossipInboundAction::PeerDisconnected(peer) => topic::InEvent::PeerDisconnected(peer),
        };
        self.drive(proto_in, now)
    }

    fn drive(&mut self, input: topic::InEvent<GossipPeerKey>, now: Instant) -> Vec<GossipOutboundAction> {
        const MAX_GOSSIP_STEP_ACTIONS: usize = 4_096;
        let mut actions = Vec::with_capacity(16);
        for out in (self.step_topic)(input, now) {
            if actions.len() >= MAX_GOSSIP_STEP_ACTIONS {
                break;
            }
            match out {
                topic::OutEvent::SendMessage(to, message) => {
                    self.stats.outbound_messages_emitted = self.stats.outbound_messages_emitted.saturating_add(1);
                    actions.push(GossipOutboundAction::SendWireMessage { to, message });
                }
                topic::OutEvent::ScheduleTimer(delay, timer) => {
                    actions.push(GossipOutboundAction::ScheduleTimer { delay, timer });
                }
                topic::OutEvent::DisconnectPeer(peer) => {
                    actions.push(GossipOutboundAction::DisconnectPeer(peer));
                }
                topic::OutEvent::PeerData(_peer, _data) => {
                    // Strictly suppress all inbound PeerData so gossip can NEVER feed plaintext
                    // addresses or relay URLs into address lookup.
                    self.stats.suppressed_inbound_peer_data_events =
                        self.stats.suppressed_inbound_peer_data_events.saturating_add(1);
                }
                topic::OutEvent::EmitEvent(ev) => match ev {
                    topic::Event::NeighborUp(peer) => actions.push(GossipOutboundAction::NeighborUp(peer)),
                    topic::Event::NeighborDown(peer) => actions.push(GossipOutboundAction::NeighborDown(peer)),
                    topic::Event::Received(msg) => actions.push(GossipOutboundAction::DeliverFrame {
                        delivered_from: msg.delivered_from,
                        payload_bytes: msg.content.to_vec(),
                    }),
                    _ => {}
                },
                _ => {}
            }
        }
        actions
    }
}
