//! Outbound Raft transport: the persistent client endpoint and its three-step exchange (local
//! bind, dial, frame), which the send round of `round` bounds step by step.

use super::*;

/// The node's one client endpoint binds its local socket, dials an admitted peer and then carries
/// the envelope's frame.
impl round::PeerLink for crate::fabric_transport::ClientEndpoint {
    type Bound = crate::fabric_transport::BoundClient;
    type Dialed = crate::fabric_transport::DialedExchange;
    type Peer = crate::fabric_transport::ClientInput;

    async fn bind(&self, timeout: std::time::Duration) -> crate::failures::Result<Self::Bound> {
        crate::fabric_transport::ClientEndpoint::bind(self, timeout).await
    }

    async fn dial(
        bound: &Self::Bound,
        mut peer: crate::fabric_transport::ClientInput,
        message: &ReplicaMessage,
        timeout: std::time::Duration,
    ) -> crate::failures::Result<Self::Dialed> {
        peer.request_ref.clone_from(&message.envelope_ref);
        bound.dial(peer, &message.bytes, timeout).await
    }

    async fn exchange(
        dialed: Self::Dialed,
        message: &ReplicaMessage,
        timeout: std::time::Duration,
    ) -> crate::failures::Result<String> {
        let evidence = dialed.exchange(&message.bytes, timeout).await?;
        if evidence.delivery != crate::fabric_transport::DeliveryOutcome::Delivered {
            return Err(crate::failures::Failure::invalid_harness(
                "live Raft Iroh transport completed without delivered frame evidence",
            ));
        }
        Ok(evidence.acknowledgement_ref)
    }
}

/// The one client endpoint every peer's exchange dials from. Peers must share the node's client
/// address and capability; a transport whose peers disagree is denied rather than given an
/// endpoint per peer.
pub(super) fn shared_client_endpoint(
    peers: &std::collections::BTreeMap<String, crate::fabric_transport::ClientInput>,
) -> crate::failures::Result<crate::fabric_transport::ClientEndpoint> {
    let first = peers.values().next().ok_or_else(|| {
        crate::failures::Failure::invalid_harness("live Raft Iroh transport requires at least one admitted peer")
    })?;
    let client = crate::fabric_transport::ClientEndpoint::new(first.bind_addr, first.capability.clone())?;
    if !peers.values().all(|input| client.is_bound_input(input)) {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft Iroh transport peers must share one client bind address and capability",
        ));
    }
    Ok(client)
}

pub(super) fn validate_peer_id(peer: &str) -> crate::failures::Result<()> {
    if peer.is_empty()
        || !peer.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
    {
        return Err(crate::failures::Failure::invalid_harness("live Raft Iroh peer id is empty or malformed"));
    }
    Ok(())
}
