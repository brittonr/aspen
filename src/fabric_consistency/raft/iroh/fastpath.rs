//! The consensus fast path's own Iroh protocol beside the Raft protocol.
//!
//! Fast-path frames travel under their own ALPN, never as a Raft `Message` variant, so a group
//! whose acceleration is not admitted never binds this protocol and never carries one of these
//! frames. The protocol reuses the Raft transport's machinery unchanged: the admitted-peer
//! handshake refuses unadmitted endpoints, the frame's sender is bound to the authenticated
//! endpoint's admitted peer before the listener acknowledges it, and ingress runs through the same
//! bounded [`ReplicaIngressPump`] delivery budget. Payloads are opaque here; the fast-path shell
//! supplies the decoder that names a frame's sender.

use super::*;

/// The fast path's ALPN; the Raft protocol never registers it.
pub const FAST_PATH_ALPN: &str = "molten/consensus-fastpath/1";
const FAST_PATH_PROTOCOL_ID: &str = "consensus-fastpath";

/// Names the sender and content ref of fast-path frame bytes, or refuses them.
pub type FastPathSenderOf = fn(&[u8]) -> crate::failures::Result<(String, String)>;

/// The fast-path protocol: the Raft descriptor's framing, limits, and registration under the fast
/// path's own protocol id and ALPN.
// r[impl molten.fabric_transport.raft_peer_auth_and_isolation]
pub fn fast_path_protocol(
    raft: &crate::fabric_transport::ProtocolDescriptor,
) -> crate::fabric_transport::ProtocolDescriptor {
    let mut protocol = raft.clone();
    FAST_PATH_PROTOCOL_ID.clone_into(&mut protocol.protocol_id);
    FAST_PATH_ALPN.clone_into(&mut protocol.alpn);
    protocol
}

fn require_fast_path_alpn(alpn: &str) -> crate::failures::Result<()> {
    if alpn != FAST_PATH_ALPN {
        return Err(crate::failures::Failure::invalid_harness(
            "fast-path transport requires the fast-path ALPN, not the Raft protocol",
        ));
    }
    Ok(())
}

/// Outbound fast-path transport: one persistent client endpoint, one admitted input per peer.
#[derive(Debug)]
pub struct FastPathTransportPort {
    peers: std::collections::BTreeMap<String, crate::fabric_transport::ClientInput>,
    client: crate::fabric_transport::ClientEndpoint,
    timeout: std::time::Duration,
}

impl FastPathTransportPort {
    pub fn new(
        peers: std::collections::BTreeMap<String, crate::fabric_transport::ClientInput>,
        timeout: std::time::Duration,
    ) -> crate::failures::Result<Self> {
        if peers.is_empty() || timeout.is_zero() {
            return Err(crate::failures::Failure::invalid_harness(
                "fast-path transport requires an admitted peer and a positive timeout",
            ));
        }
        for (peer, input) in &peers {
            egress::validate_peer_id(peer)?;
            require_fast_path_alpn(&input.protocol.alpn)?;
            require_fast_path_alpn(&input.expected.alpn)?;
        }
        let client = egress::shared_client_endpoint(&peers)?;
        Ok(Self { peers, client, timeout })
    }

    /// Exchange one frame with its admitted peer and return the acknowledgement ref.
    pub async fn send(&self, to: &str, payload: &[u8]) -> crate::failures::Result<String> {
        let mut input = self.peers.get(to).cloned().ok_or_else(|| {
            crate::failures::Failure::invalid_harness("fast-path transport has no admitted endpoint for peer")
        })?;
        input.request_ref = crate::codec::content_ref_from_bytes(payload);
        let evidence = self.client.exchange_frame(input, payload, self.timeout).await?;
        if evidence.delivery != crate::fabric_transport::DeliveryOutcome::Delivered {
            return Err(crate::failures::Failure::invalid_harness(
                "fast-path transport completed without delivered frame evidence",
            ));
        }
        Ok(evidence.acknowledgement_ref)
    }
}

/// One delivered fast-path frame, authenticated to its admitted sender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedFastPathFrame {
    pub payload: Vec<u8>,
    pub peer_id: String,
    pub transport_evidence: crate::fabric_transport::FrameEvidence,
}

/// The fast-path listener as an ingress frame source.
pub struct FastPathFrameSource {
    listener: crate::fabric_transport::Listener,
    sender_of: FastPathSenderOf,
}

impl FastPathFrameSource {
    /// Wrap a listener bound with [`fast_path_protocol`]; a Raft listener is refused.
    pub fn new(
        listener: crate::fabric_transport::Listener,
        sender_of: FastPathSenderOf,
    ) -> crate::failures::Result<Self> {
        require_fast_path_alpn(&listener.handoff().descriptor.alpn)?;
        Ok(Self { listener, sender_of })
    }

    pub fn into_listener(self) -> crate::fabric_transport::Listener {
        self.listener
    }
}

impl ReplicaFrameSource for FastPathFrameSource {
    type Frame = ReceivedFastPathFrame;

    fn poll_frame<'a>(
        &'a mut self,
        session_ref: &'a str,
        timeout: std::time::Duration,
    ) -> ReplicaFrameFuture<'a, Self::Frame> {
        Box::pin(poll_fast_path_frame(&mut self.listener, self.sender_of, session_ref, timeout))
    }

    fn retire_abandoned_sessions(&mut self) -> crate::failures::Result<u64> {
        self.listener.retire_abandoned_sessions()
    }
}

/// Poll one fast-path connection. The frame's sender is bound to the authenticated endpoint's
/// admitted peer before the listener acknowledges it, so a spoofed sender obtains no evidence.
// r[impl molten.fabric_transport.raft_peer_auth_and_isolation]
async fn poll_fast_path_frame(
    listener: &mut crate::fabric_transport::Listener,
    sender_of: FastPathSenderOf,
    session_ref: &str,
    timeout: std::time::Duration,
) -> crate::failures::Result<PolledReplicaFrame<ReceivedFastPathFrame>> {
    let mut is_spoofed_sender = false;
    let derive = |peer_id: &str, payload: &[u8]| {
        let (sender, frame_ref) = sender_of(payload)?;
        if sender != peer_id {
            is_spoofed_sender = true;
            return Err(crate::failures::Failure::invalid_harness(
                "fast-path frame sender differs from the authenticated remote endpoint's admitted peer",
            ));
        }
        Ok(frame_ref)
    };
    let polled = listener.poll_one_derived_frame(session_ref, timeout, derive).await?;
    debug_assert!(!session_ref.is_empty());
    debug_assert!(!timeout.is_zero());
    Ok(match polled {
        crate::fabric_transport::ListenerPoll::Idle => Ok(None),
        crate::fabric_transport::ListenerPoll::Received(received) => Ok(Some(ReceivedFastPathFrame {
            payload: received.payload,
            peer_id: received.peer_id,
            transport_evidence: received.evidence,
        })),
        crate::fabric_transport::ListenerPoll::Rejected(rejection) => {
            Err(rejected_frame(rejection.kind, rejection.failure, is_spoofed_sender))
        }
    })
}
