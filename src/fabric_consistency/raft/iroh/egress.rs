//! Outbound Raft transport: the persistent client endpoint, per-envelope send preparation and the
//! concurrent send round.

use super::*;

/// One peer's envelopes of a round, in round order, each with its position in the round.
type PeerChain = Vec<(usize, crate::fabric_transport::ClientInput, ReplicaMessage)>;

pub(super) fn prepare_send(
    peers: &std::collections::BTreeMap<String, crate::fabric_transport::ClientInput>,
    envelope: &ReplicaMessageEnvelope,
) -> crate::error::Result<(crate::fabric_transport::ClientInput, ReplicaMessage)> {
    let message = replica_message(envelope)?;
    let mut input = peers.get(&envelope.to).cloned().ok_or_else(|| {
        crate::error::Failure::invalid_harness("live Raft Iroh transport has no admitted endpoint for peer")
    })?;
    input.request_ref.clone_from(&message.envelope_ref);
    Ok((input, message))
}

/// Exchange one prepared envelope and return its acknowledgement ref.
pub(super) async fn deliver(
    client: &crate::fabric_transport::ClientEndpoint,
    input: crate::fabric_transport::ClientInput,
    message: &ReplicaMessage,
    timeout: std::time::Duration,
) -> crate::error::Result<String> {
    let evidence = client.exchange_frame(input, &message.bytes, timeout).await?;
    if evidence.delivery != crate::fabric_transport::DeliveryOutcome::Delivered {
        return Err(crate::error::Failure::invalid_harness(
            "live Raft Iroh transport completed without delivered frame evidence",
        ));
    }
    Ok(evidence.acknowledgement_ref)
}

/// One send round, one result per envelope in round order. Each peer's envelopes go out in their
/// order in that peer's own task, and the peers' tasks run concurrently from the one client
/// endpoint under one transport timeout each, so the round ends within one transport timeout
/// however many peers fail. An envelope its peer's task never reached fails as a timeout.
// r[impl molten.consensus.raft_replication_and_recovery_liveness]
pub(super) async fn send_round(
    client: &crate::fabric_transport::ClientEndpoint,
    peers: &std::collections::BTreeMap<String, crate::fabric_transport::ClientInput>,
    envelopes: &[&ReplicaMessageEnvelope],
    timeout: std::time::Duration,
) -> Vec<crate::error::Result<String>> {
    let mut results = Vec::with_capacity(envelopes.len());
    let mut chains = std::collections::BTreeMap::<String, PeerChain>::new();
    for (position, envelope) in envelopes.iter().enumerate() {
        match prepare_send(peers, envelope) {
            Ok((input, message)) => {
                chains.entry(envelope.to.clone()).or_default().push((position, input, message));
                results.push(None);
            }
            Err(failure) => results.push(Some(Err(failure))),
        }
    }
    let mut tasks = tokio::task::JoinSet::new();
    for chain in chains.into_values() {
        tasks.spawn(deliver_chain(client.clone(), chain, timeout));
    }
    while let Some(joined) = tasks.join_next().await {
        for (position, result) in joined.unwrap_or_default() {
            if let Some(slot) = results.get_mut(position) {
                *slot = Some(result);
            }
        }
    }
    results
        .into_iter()
        .map(|result| {
            result.unwrap_or_else(|| {
                Err(crate::error::Failure::classified(
                    crate::error::FailureClass::Timeout,
                    "live Raft send round ended before this envelope reached its peer",
                ))
            })
        })
        .collect()
}

/// Deliver one peer's envelopes in order until they are done or the transport timeout passes.
async fn deliver_chain(
    client: crate::fabric_transport::ClientEndpoint,
    chain: PeerChain,
    timeout: std::time::Duration,
) -> Vec<(usize, crate::error::Result<String>)> {
    let mut delivered = Vec::with_capacity(chain.len());
    let deliveries = async {
        for (position, input, message) in chain {
            let result = deliver(&client, input, &message, timeout).await;
            delivered.push((position, result));
        }
    };
    let _within_timeout = tokio::time::timeout(timeout, deliveries).await;
    delivered
}

/// The one client endpoint every peer's exchange dials from. Peers must share the node's client
/// address and capability; a transport whose peers disagree is denied rather than given an
/// endpoint per peer.
pub(super) fn shared_client_endpoint(
    peers: &std::collections::BTreeMap<String, crate::fabric_transport::ClientInput>,
) -> crate::error::Result<crate::fabric_transport::ClientEndpoint> {
    let first = peers.values().next().ok_or_else(|| {
        crate::error::Failure::invalid_harness("live Raft Iroh transport requires at least one admitted peer")
    })?;
    let client = crate::fabric_transport::ClientEndpoint::new(first.bind_addr, first.capability.clone())?;
    if !peers.values().all(|input| client.is_bound_input(input)) {
        return Err(crate::error::Failure::invalid_harness(
            "live Raft Iroh transport peers must share one client bind address and capability",
        ));
    }
    Ok(client)
}

pub(super) fn validate_peer_id(peer: &str) -> crate::error::Result<()> {
    if peer.is_empty()
        || !peer.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
    {
        return Err(crate::error::Failure::invalid_harness("live Raft Iroh peer id is empty or malformed"));
    }
    Ok(())
}
