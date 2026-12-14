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
    client.release(exchanged.is_ok(), timeout).await;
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

pub(super) struct NetworkFrame {
    pub(super) payload_ref: String,
    pub(super) acknowledgement_ref: String,
    pub(super) payload_bytes: u64,
}

pub(super) struct ClientNetworkFrame {
    pub(super) frame: NetworkFrame,
    pub(super) remote_transport_identity_ref: String,
}

pub(super) struct ServerNetworkFrame {
    pub(super) frame: NetworkFrame,
    pub(super) request_ref: String,
    pub(super) payload: Vec<u8>,
}

pub(super) async fn run_server_exchange<F>(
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
    write_bounded_frame(&mut send, &payload, session.resources.max_frame_bytes, timeout).await?;
    tokio::time::timeout(timeout, connection.closed())
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process peer close timed out"))?;
    let payload_ref = frame_ref(&request_ref, &payload);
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

pub(super) struct ClientDialInput<'a> {
    pub(super) endpoint: &'a iroh::Endpoint,
    pub(super) endpoint_addr: iroh::EndpointAddr,
    pub(super) alpn: &'a [u8],
    pub(super) session: &'a mut CrossProcessSessionState,
    pub(super) generation: u64,
    pub(super) timeout: std::time::Duration,
}

/// A client connection whose handshake authenticated the admitted descriptor identity.
pub(super) struct ClientConnection {
    pub(super) connection: iroh::endpoint::Connection,
    pub(super) remote_transport_identity_ref: String,
}

/// Dial and authenticate the admitted endpoint, and record the session as established.
pub(super) async fn dial_client_connection(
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
    Ok(ClientConnection {
        connection,
        remote_transport_identity_ref,
    })
}

pub(super) struct ClientFrameInput<'a> {
    pub(super) connection: ClientConnection,
    pub(super) session: &'a mut CrossProcessSessionState,
    pub(super) request_ref: &'a str,
    pub(super) payload: &'a [u8],
    pub(super) generation: u64,
    pub(super) timeout: std::time::Duration,
}

/// Carry one frame over an established client connection and await its acknowledgement.
pub(super) async fn run_client_frame(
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
    let acknowledgement = read_bounded_frame(&mut receive, session.resources.max_frame_bytes, timeout).await?;
    if acknowledgement != payload {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "cross-process acknowledgement payload mismatch",
        ));
    }
    *session = apply_cross_process_session_command(session, &CrossProcessSessionCommand::AcknowledgeFrame {
        payload_bytes,
        callback_generation: generation,
    })
    .map_err(|issues| validation_error("cross-process acknowledgement", &issues))?
    .next;
    connection.close(IROH_CLOSE_CODE.into(), CLIENT_CLOSE_REASON);
    let payload_ref = frame_ref(request_ref, payload);
    Ok(ClientNetworkFrame {
        frame: NetworkFrame {
            acknowledgement_ref: payload_ref.clone(),
            payload_ref,
            payload_bytes,
        },
        remote_transport_identity_ref,
    })
}
