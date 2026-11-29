mod egress;
mod fastpath;
mod pump;

pub use fastpath::*;

use super::*;

/// Outbound Raft transport. Every exchange egresses from one persistent client endpoint bound to
/// the node's client address, so a send to a stopped voter never makes the next send rebind it.
#[derive(Debug)]
pub struct ReplicaTransportPort {
    protocol_ref: String,
    peers: std::collections::BTreeMap<String, crate::fabric_transport::ClientInput>,
    client: crate::fabric_transport::ClientEndpoint,
    timeout: std::time::Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedReplicaEvent {
    pub event: ReplicaEvent,
    pub transport_evidence: crate::fabric_transport::FrameEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaTransportRefs {
    pub request_ref: String,
}

pub const MAX_REPLICA_INGRESS_EVENTS: usize = 256;
pub const MAX_REPLICA_INGRESS_DELIVERIES: u64 = 65_536;
pub const MAX_REPLICA_INGRESS_DELIVERY_WINDOW: std::time::Duration = std::time::Duration::from_secs(3_600);

/// Ingress admits at most `delivery_limit` deliveries per `delivery_window`: a rate, not a lifetime
/// total. A spent budget pauses polling until the window ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaIngressConfig {
    pub session_ref: String,
    pub accept_timeout: std::time::Duration,
    pub event_capacity: usize,
    pub delivery_limit: u64,
    pub delivery_window: std::time::Duration,
}

/// One bounded payload poll: a decoded frame, idle deadline, or a rejected connection. A rejected
/// connection ends only that connection, without acknowledgement. The frame source's outer result
/// separately carries fatal listener failures; the decoded frame stays inline.
pub type PolledReplicaFrame<T = ReceivedReplicaEvent> = std::result::Result<Option<T>, RejectedReplicaFrame>;

pub type ReplicaFrameFuture<'a, T = ReceivedReplicaEvent> =
    std::pin::Pin<Box<dyn Future<Output = crate::error::Result<PolledReplicaFrame<T>>> + Send + 'a>>;

/// Why ingress dropped one connection without delivering an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectedReplicaFrame {
    /// The connection failed or stalled (handshake, stream, frame bound, peer close) or its payload
    /// is not a canonical Raft envelope.
    Connection(crate::error::Failure),
    /// The authenticated remote endpoint is not admitted, or it is not the admitted endpoint of the
    /// envelope's `from` voter.
    Unauthenticated(crate::error::Failure),
}

impl RejectedReplicaFrame {
    pub fn failure(&self) -> &crate::error::Failure {
        match self {
            Self::Connection(failure) | Self::Unauthenticated(failure) => failure,
        }
    }
}

/// A source of peer frames for the ingress pump. An outer `Err` is a listener failure and ends
/// ingress; an inner `Err` is one rejected connection that the pump drops and counts. The Raft
/// listener yields Raft events; the fast-path listener of `fastpath` yields fast-path frames
/// through the same authentication and delivery budget.
pub trait ReplicaFrameSource: Send + 'static {
    type Frame: Send + 'static;

    fn poll_frame<'a>(
        &'a mut self,
        session_ref: &'a str,
        timeout: std::time::Duration,
    ) -> ReplicaFrameFuture<'a, Self::Frame>;

    /// Retire the one session a poll cancelled mid-session left counted (0 or 1), before the
    /// source is returned for drain. Any other counted session must stay counted.
    fn retire_abandoned_sessions(&mut self) -> crate::error::Result<u64> {
        Ok(0)
    }
}

impl ReplicaFrameSource for crate::fabric_transport::Listener {
    type Frame = ReceivedReplicaEvent;

    fn poll_frame<'a>(&'a mut self, session_ref: &'a str, timeout: std::time::Duration) -> ReplicaFrameFuture<'a> {
        Box::pin(poll_listener_frame(self, session_ref, timeout))
    }

    fn retire_abandoned_sessions(&mut self) -> crate::error::Result<u64> {
        crate::fabric_transport::Listener::retire_abandoned_sessions(self)
    }
}

pub trait ReplicaListenerSource {
    fn admitted_listener(&mut self) -> crate::error::Result<&mut crate::fabric_transport::Listener>;
}

impl ReplicaListenerSource for crate::fabric_transport::Listener {
    fn admitted_listener(&mut self) -> crate::error::Result<&mut crate::fabric_transport::Listener> {
        Ok(self)
    }
}

impl ReplicaListenerSource for Option<crate::fabric_transport::Listener> {
    fn admitted_listener(&mut self) -> crate::error::Result<&mut crate::fabric_transport::Listener> {
        self.as_mut()
            .ok_or_else(|| crate::error::Failure::invalid_harness("live Raft listener is detached from its owner"))
    }
}

pub struct ReplicaIngressPump<S: ReplicaFrameSource = crate::fabric_transport::Listener> {
    events: tokio::sync::mpsc::Receiver<S::Frame>,
    cancel: Option<tokio::sync::oneshot::Sender<()>>,
    task: Option<tokio::task::JoinHandle<crate::error::Result<S>>>,
    dropped_frames: std::sync::Arc<std::sync::atomic::AtomicU64>,
    authentication_failures: std::sync::Arc<std::sync::atomic::AtomicU64>,
    abandoned_sessions: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl ReplicaTransportPort {
    pub fn new(
        protocol_ref: String,
        peers: std::collections::BTreeMap<String, crate::fabric_transport::ClientInput>,
        timeout: std::time::Duration,
    ) -> crate::error::Result<Self> {
        crate::preserves_rail::validate_content_ref(&protocol_ref)?;
        if peers.is_empty() {
            return Err(crate::error::Failure::invalid_harness(
                "live Raft Iroh transport requires at least one admitted peer",
            ));
        }
        if timeout.is_zero() {
            return Err(crate::error::Failure::invalid_harness("live Raft Iroh transport timeout must be positive"));
        }
        for peer in peers.keys() {
            egress::validate_peer_id(peer)?;
        }
        let client = egress::shared_client_endpoint(&peers)?;
        Ok(Self {
            protocol_ref,
            peers,
            client,
            timeout,
        })
    }

    pub fn protocol_ref(&self) -> &str {
        &self.protocol_ref
    }

    /// Send one envelope to its admitted peer and return the acknowledgement ref.
    pub async fn send(&mut self, envelope: &ReplicaMessageEnvelope) -> crate::error::Result<String> {
        let (input, message) = egress::prepare_send(&self.peers, envelope)?;
        egress::deliver(&self.client, input, &message, self.timeout).await
    }
}

impl ReplicaIngressPump {
    pub fn spawn(
        listener: crate::fabric_transport::Listener,
        config: ReplicaIngressConfig,
    ) -> crate::error::Result<Self> {
        Self::spawn_source(listener, config)
    }
}

impl ReplicaTransportEffects for ReplicaTransportPort {
    fn send_round<'a>(&'a mut self, envelopes: &'a [&'a ReplicaMessageEnvelope]) -> ReplicaSendRoundFuture<'a> {
        Box::pin(egress::send_round(&self.client, &self.peers, envelopes, self.timeout))
    }
}

// r[impl molten.fabric_consistency.live_service_ports]
pub async fn receive_replica_event<L: ReplicaListenerSource>(
    listener: &mut L,
    session_ref: &str,
    timeout: std::time::Duration,
) -> crate::error::Result<ReceivedReplicaEvent> {
    poll_replica_event(listener, session_ref, timeout)
        .await?
        .ok_or_else(|| crate::error::Failure::invalid_harness("cross-process listener accept timed out"))
}

async fn poll_replica_event<L: ReplicaListenerSource>(
    listener: &mut L,
    session_ref: &str,
    timeout: std::time::Duration,
) -> crate::error::Result<Option<ReceivedReplicaEvent>> {
    let listener = listener.admitted_listener()?;
    poll_listener_frame(listener, session_ref, timeout)
        .await?
        .map_err(|rejected| rejected.failure().clone())
}

/// Poll one listener connection, separating a rejected connection from listener failures. The
/// envelope sender is bound to the admitted voter of the authenticated remote endpoint before the
/// transport acknowledges, so a spoofed `from` never obtains delivered-frame evidence.
// r[impl molten.fabric_transport.raft_peer_auth_and_isolation]
async fn poll_listener_frame(
    listener: &mut crate::fabric_transport::Listener,
    session_ref: &str,
    timeout: std::time::Duration,
) -> crate::error::Result<PolledReplicaFrame> {
    let mut is_spoofed_sender = false;
    let derive = |peer_id: &str, payload: &[u8]| {
        let envelope = parse_replica_message(payload)?;
        if envelope.from != peer_id {
            is_spoofed_sender = true;
            return Err(crate::error::Failure::invalid_harness(
                "live Raft envelope sender differs from the authenticated remote endpoint's admitted voter",
            ));
        }
        Ok(replica_message(&envelope)?.envelope_ref)
    };
    let polled = listener.poll_one_derived_frame(session_ref, timeout, derive).await?;
    Ok(match polled {
        crate::fabric_transport::ListenerPoll::Idle => Ok(None),
        crate::fabric_transport::ListenerPoll::Received(received) => received_event(received).map(Some),
        crate::fabric_transport::ListenerPoll::Rejected(rejection) => {
            Err(rejected_frame(rejection.kind, rejection.failure, is_spoofed_sender))
        }
    })
}

/// An unadmitted endpoint, or an admitted one speaking for another sender, is an authentication
/// failure; any other rejected connection is a connection failure.
fn rejected_frame(
    kind: crate::fabric_transport::ConnectionRejectionKind,
    failure: crate::error::Failure,
    is_spoofed_sender: bool,
) -> RejectedReplicaFrame {
    match kind {
        crate::fabric_transport::ConnectionRejectionKind::UnadmittedPeer => {
            RejectedReplicaFrame::Unauthenticated(failure)
        }
        crate::fabric_transport::ConnectionRejectionKind::Session if is_spoofed_sender => {
            RejectedReplicaFrame::Unauthenticated(failure)
        }
        crate::fabric_transport::ConnectionRejectionKind::Handshake
        | crate::fabric_transport::ConnectionRejectionKind::Session => RejectedReplicaFrame::Connection(failure),
    }
}

fn received_event(
    received: crate::fabric_transport::ReceivedFrame,
) -> std::result::Result<ReceivedReplicaEvent, RejectedReplicaFrame> {
    let envelope = parse_replica_message(&received.payload).map_err(RejectedReplicaFrame::Connection)?;
    let refs = replica_transport_refs(&envelope).map_err(RejectedReplicaFrame::Connection)?;
    let payload_bytes = u64::try_from(received.payload.len()).map_err(|_| {
        RejectedReplicaFrame::Connection(crate::error::Failure::invalid_harness(
            "live Raft received payload length exceeds u64",
        ))
    })?;
    if received.evidence.request_ref != refs.request_ref || received.evidence.payload_bytes != payload_bytes {
        return Err(RejectedReplicaFrame::Connection(crate::error::Failure::invalid_harness(
            "live Raft received payload shape does not match transport evidence",
        )));
    }
    Ok(ReceivedReplicaEvent {
        event: ReplicaEvent::Message { envelope },
        transport_evidence: received.evidence,
    })
}

pub fn replica_transport_refs(envelope: &ReplicaMessageEnvelope) -> crate::error::Result<ReplicaTransportRefs> {
    Ok(ReplicaTransportRefs {
        request_ref: replica_message(envelope)?.envelope_ref,
    })
}

pub(super) fn validate_ingress_config(config: &ReplicaIngressConfig) -> crate::error::Result<()> {
    crate::preserves_rail::validate_content_ref(&config.session_ref)?;
    if config.accept_timeout.is_zero() {
        return Err(crate::error::Failure::invalid_harness("live Raft ingress timeout must be positive"));
    }
    if config.event_capacity == 0 || config.event_capacity > MAX_REPLICA_INGRESS_EVENTS {
        return Err(crate::error::Failure::invalid_harness("live Raft ingress capacity is outside its static bound"));
    }
    if config.delivery_limit == 0 || config.delivery_limit > MAX_REPLICA_INGRESS_DELIVERIES {
        return Err(crate::error::Failure::invalid_harness(
            "live Raft ingress delivery limit is outside its static bound",
        ));
    }
    if config.delivery_window.is_zero() || config.delivery_window > MAX_REPLICA_INGRESS_DELIVERY_WINDOW {
        return Err(crate::error::Failure::invalid_harness(
            "live Raft ingress delivery window is outside its static bound",
        ));
    }
    Ok(())
}
