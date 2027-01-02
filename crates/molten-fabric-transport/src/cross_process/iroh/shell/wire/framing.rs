use super::*;

/// One exchange on a one-shot client endpoint, released within `timeout` when it returns. A sender
/// with a fixed client address and repeated exchanges keeps one `ClientEndpoint` instead.
// r[impl molten.fabric_transport.cross_process_endpoint]
// r[impl molten.fabric_transport.cross_process_session]
pub async fn exchange_frame(
    input: ClientInput,
    payload: &[u8],
    timeout: std::time::Duration,
) -> molten_node_host::error::Result<FrameEvidence> {
    let client = ClientEndpoint::new(input.bind_addr, input.capability.clone())?;
    let exchanged = client.exchange_frame(input, payload, timeout).await;
    let disposition = if exchanged.is_ok() {
        super::super::core::ExchangeDisposition::Completed
    } else {
        super::super::core::ExchangeDisposition::Aborted
    };
    client.release(disposition, timeout).await;
    exchanged
}

/// Test support: dial `input`'s admitted endpoint offering `alpn` and return the connection without
/// opening a stream, like a peer that stalls after its handshake. The endpoint must outlive it.
#[cfg(any(test, feature = "test-fixtures"))]
pub async fn connect_without_exchange(
    input: ClientInput,
    alpn: &[u8],
    timeout: std::time::Duration,
) -> molten_node_host::error::Result<(iroh::Endpoint, iroh::endpoint::Connection)> {
    let dial_plan = admit_endpoint_import(
        &input.profile.profile,
        &input.protocol,
        &input.endpoint.descriptor,
        &input.expected,
        input.admission,
    )
    .map_err(|issues| validation_error("cross-process endpoint import", &issues))?;
    let endpoint = bind_explicit_endpoint(input.bind_addr, input.capability, alpn).await?;
    let connection = tokio::time::timeout(timeout, endpoint.connect(endpoint_addr(&dial_plan)?, alpn))
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process connect timed out"))?
        .map_err(error)?;
    Ok((endpoint, connection))
}

pub(in crate::cross_process::quic) struct NetworkFrame {
    pub(in crate::cross_process::quic) payload_ref: String,
    pub(in crate::cross_process::quic) acknowledgement_ref: String,
    pub(in crate::cross_process::quic) payload_bytes: u64,
}

pub(in crate::cross_process::quic) struct ClientNetworkFrame {
    pub(in crate::cross_process::quic) frame: NetworkFrame,
    pub(in crate::cross_process::quic) remote_transport_identity_ref: String,
}

pub(in crate::cross_process::quic) struct ServerNetworkFrame {
    pub(in crate::cross_process::quic) frame: NetworkFrame,
    pub(in crate::cross_process::quic) request_ref: String,
    pub(in crate::cross_process::quic) payload: Vec<u8>,
}

pub(in crate::cross_process::quic) async fn run_server_exchange<F>(
    connection: &iroh::endpoint::Connection,
    session: &mut CrossProcessSessionState,
    derive_request_ref: F,
    generation: u64,
    timeout: std::time::Duration,
) -> molten_node_host::error::Result<ServerNetworkFrame>
where
    F: FnOnce(&[u8]) -> molten_node_host::error::Result<String>,
{
    let (mut send, mut receive) = tokio::time::timeout(timeout, connection.accept_bi())
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process stream accept timed out"))?
        .map_err(error)?;
    let payload = read_bounded_frame(&mut receive, session.resources.max_frame_bytes, timeout).await?;
    let payload_bytes = u64::try_from(payload.len()).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("cross-process payload size does not fit u64")
    })?;
    *session = apply_cross_process_session_command(session, &CrossProcessSessionCommand::ReceiveFrame {
        payload_bytes,
        callback_generation: generation,
    })
    .map_err(|issues| validation_error("cross-process server receive", &issues))?
    .next;
    let request_ref = derive_request_ref(&payload)?;
    molten_preserves_shell::validate_content_ref(&request_ref)?;
    let compact_ack = compute_compact_digest_ack(&payload);
    write_bounded_frame(&mut send, &compact_ack, COMPACT_DIGEST_ACK_BYTES as u64, timeout).await?;
    tokio::time::timeout(timeout, connection.closed())
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process peer close timed out"))?;
    let payload_ref = frame_ref(&request_ref, &payload);
    debug_assert!(!request_ref.is_empty());
    debug_assert!(payload_bytes > 0);
    Ok(ServerNetworkFrame {
        frame: NetworkFrame {
            acknowledgement_ref: payload_ref.clone(),
            payload_ref,
            payload_bytes,
        },
        request_ref,
        payload,
    })
}

pub(in crate::cross_process::quic) struct ClientDialInput<'a> {
    pub(in crate::cross_process::quic) endpoint: &'a iroh::Endpoint,
    pub(in crate::cross_process::quic) endpoint_addr: iroh::EndpointAddr,
    pub(in crate::cross_process::quic) alpn: &'a [u8],
    pub(in crate::cross_process::quic) session: &'a mut CrossProcessSessionState,
    pub(in crate::cross_process::quic) generation: u64,
    pub(in crate::cross_process::quic) timeout: std::time::Duration,
}

/// A client connection whose handshake authenticated the admitted descriptor identity.
pub(in crate::cross_process::quic) struct ClientConnection {
    pub(in crate::cross_process::quic) connection: iroh::endpoint::Connection,
    pub(in crate::cross_process::quic) remote_transport_identity_ref: String,
}

/// Dial and authenticate the admitted endpoint, and record the session as established.
pub(in crate::cross_process::quic) async fn dial_client_connection(
    input: ClientDialInput<'_>,
) -> molten_node_host::error::Result<ClientConnection> {
    let ClientDialInput {
        endpoint,
        endpoint_addr,
        alpn,
        session,
        generation,
        timeout,
    } = input;
    let expected_remote = endpoint_addr.id;
    let connection = tokio::time::timeout(timeout, endpoint.connect(endpoint_addr, alpn))
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process connect timed out"))?
        .map_err(error)?;
    // The handshake authenticates the dialed key; the admitted import bound that key to the
    // descriptor's peer context, so the session observes the context of the authenticated endpoint.
    if connection.remote_id() != expected_remote {
        connection.close(IROH_REFUSED_CLOSE_CODE.into(), UNADMITTED_PEER_CLOSE_REASON);
        return Err(molten_node_host::error::Failure::invalid_harness(
            "cross-process client reached an endpoint other than the admitted descriptor identity",
        ));
    }
    let remote_transport_identity_ref = blake3_ref(connection.remote_id().to_string().as_bytes());
    *session = apply_cross_process_session_command(session, &CrossProcessSessionCommand::Established {
        observed_peer_context_ref: session.identity.expected_peer_context_ref.clone(),
        callback_generation: generation,
    })
    .map_err(|issues| validation_error("cross-process client establishment", &issues))?
    .next;
    debug_assert_eq!(connection.remote_id(), expected_remote);
    debug_assert!(!remote_transport_identity_ref.is_empty());
    Ok(ClientConnection {
        connection,
        remote_transport_identity_ref,
    })
}

pub(in crate::cross_process::quic) struct ClientFrameInput<'a> {
    pub(in crate::cross_process::quic) connection: ClientConnection,
    pub(in crate::cross_process::quic) session: &'a mut CrossProcessSessionState,
    pub(in crate::cross_process::quic) request_ref: &'a str,
    pub(in crate::cross_process::quic) payload: &'a [u8],
    pub(in crate::cross_process::quic) generation: u64,
    pub(in crate::cross_process::quic) timeout: std::time::Duration,
}

/// Carry one frame over an established client connection and await its acknowledgement.
pub(in crate::cross_process::quic) async fn run_client_frame(
    input: ClientFrameInput<'_>,
) -> molten_node_host::error::Result<ClientNetworkFrame> {
    let ClientFrameInput {
        connection: ClientConnection {
            connection,
            remote_transport_identity_ref,
        },
        session,
        request_ref,
        payload,
        generation,
        timeout,
    } = input;
    let payload_bytes = u64::try_from(payload.len()).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("cross-process payload size does not fit u64")
    })?;
    *session = apply_cross_process_session_command(session, &CrossProcessSessionCommand::QueueFrame {
        payload_bytes,
        callback_generation: generation,
    })
    .map_err(|issues| validation_error("cross-process client queue", &issues))?
    .next;
    *session = apply_cross_process_session_command(session, &CrossProcessSessionCommand::FrameSubmitted {
        payload_bytes,
        callback_generation: generation,
    })
    .map_err(|issues| validation_error("cross-process client submission", &issues))?
    .next;

    let (mut send, mut receive) = tokio::time::timeout(timeout, connection.open_bi())
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process stream open timed out"))?
        .map_err(error)?;
    write_bounded_frame(&mut send, payload, session.resources.max_frame_bytes, timeout).await?;
    let acknowledgement = read_bounded_frame(&mut receive, COMPACT_DIGEST_ACK_BYTES as u64, timeout).await?;
    verify_compact_digest_ack(payload, &acknowledgement)?;
    *session = apply_cross_process_session_command(session, &CrossProcessSessionCommand::AcknowledgeFrame {
        payload_bytes,
        callback_generation: generation,
    })
    .map_err(|issues| validation_error("cross-process acknowledgement", &issues))?
    .next;
    connection.close(IROH_CLOSE_CODE.into(), CLIENT_CLOSE_REASON);
    let payload_ref = frame_ref(request_ref, payload);
    debug_assert_eq!(acknowledgement.len(), COMPACT_DIGEST_ACK_BYTES);
    debug_assert!(payload_bytes > 0);
    Ok(ClientNetworkFrame {
        frame: NetworkFrame {
            acknowledgement_ref: payload_ref.clone(),
            payload_ref,
            payload_bytes,
        },
        remote_transport_identity_ref,
    })
}
