use super::*;

pub(super) fn observation(
    connection: &iroh::endpoint::Connection,
    peer: &DirectPeerBinding,
    protocol: &ProtocolDescriptor,
    role: EndpointParticipantRole,
) -> ReceiveObservation {
    ReceiveObservation {
        peer_identity: connection.remote_id().to_string(),
        peer_context_ref: peer.peer_context_ref.clone(),
        service_id: protocol.service_id.clone(),
        alpn: String::from_utf8_lossy(connection.alpn()).into_owned(),
        generation: protocol.generation,
        role,
    }
}

pub(super) fn validate_request(
    request: &DirectStreamRequest,
    protocol: &ProtocolDescriptor,
) -> molten_transport_fabric::fabric::BoundaryResult<()> {
    for reference in [&request.request_ref, &request.operation_ref, &request.resource_ref] {
        molten_preserves_shell::validate_content_ref(reference).map_err(port_error)?;
    }
    if request.generation != protocol.generation {
        return Err(molten_transport_fabric::fabric::BoundaryError::malformed("direct request generation mismatch"));
    }
    Ok(())
}

pub(super) fn validate_bind(address: std::net::SocketAddr) -> molten_transport_fabric::fabric::BoundaryResult<()> {
    if address.ip().is_unspecified() || address.ip().is_multicast() {
        return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
            "direct profile requires one explicit unicast bind",
        ));
    }
    Ok(())
}

pub(super) fn observe_path(connection: &iroh::endpoint::Connection) -> Result<DirectStreamPath, DirectStreamTerminal> {
    connection
        .paths()
        .iter()
        .find_map(|path| {
            if !path.is_selected() {
                return None;
            }
            if let iroh::TransportAddr::Ip(address) = path.remote_addr() {
                Some(Ok(if address.ip().is_loopback() {
                    DirectStreamPath::DirectLoopback
                } else {
                    DirectStreamPath::DirectIp
                }))
            } else {
                Some(Err(DirectStreamTerminal::Denied))
            }
        })
        .unwrap_or(Err(DirectStreamTerminal::Denied))
}

pub(in super::super) async fn bind_endpoint(
    address: std::net::SocketAddr,
    capability: EndpointCapability,
    alpn: &[u8],
    bounds: &DirectStreamBounds,
) -> molten_node_host::error::Result<iroh::Endpoint> {
    let window = iroh::endpoint::VarInt::from_u64(bounds.max_frame_bytes.saturating_mul(2).saturating_add(512))
        .map_err(error)?;
    debug_assert!(!alpn.is_empty());
    debug_assert!(bounds.max_frame_bytes > 0);
    let config = iroh::endpoint::QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(1_u8.into())
        .max_concurrent_uni_streams(0_u8.into())
        .stream_receive_window(window)
        .receive_window(window)
        .send_window(bounds.max_frame_bytes.saturating_mul(2).saturating_add(512))
        .datagram_receive_buffer_size(None)
        .datagram_send_buffer_size(0)
        .max_idle_timeout(Some(std::time::Duration::from_millis(bounds.idle_timeout_ms).try_into().map_err(error)?))
        .build();
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .clear_ip_transports()
        .bind_addr(address)
        .map_err(error)?
        .secret_key(capability.secret_key)
        .alpns(vec![alpn.to_vec()])
        .transport_config(config)
        .bind()
        .await
        .map_err(error)
}

pub(super) fn port_error(error: impl std::fmt::Display) -> molten_transport_fabric::fabric::BoundaryError {
    molten_transport_fabric::fabric::BoundaryError::malformed(error.to_string())
}

pub(super) fn finish_session(
    session: &mut Option<CrossProcessSessionState>,
    terminal: DirectStreamTerminal,
    request: &DirectStreamRequest,
    contract: &str,
) -> molten_transport_fabric::fabric::BoundaryResult<()> {
    let Some(state) = session.as_mut() else {
        return Ok(());
    };
    let command = if terminal == DirectStreamTerminal::Clean {
        CrossProcessSessionCommand::Close
    } else {
        CrossProcessSessionCommand::Fail {
            class: match terminal {
                DirectStreamTerminal::Cancelled => SessionTerminalClass::Cancelled,
                DirectStreamTerminal::Timeout => SessionTerminalClass::Timeout,
                DirectStreamTerminal::Clean
                | DirectStreamTerminal::Denied
                | DirectStreamTerminal::Disconnected
                | DirectStreamTerminal::Malformed
                | DirectStreamTerminal::OverBound => SessionTerminalClass::AdapterFailure,
            },
            delivery_definitive: false,
        }
    };
    apply_session(state, command)
        .map_err(|terminal| molten_transport_fabric::fabric::BoundaryError::transport(terminal.as_str()))?;
    apply_session(state, CrossProcessSessionCommand::BeginCleanup)
        .map_err(|terminal| molten_transport_fabric::fabric::BoundaryError::transport(terminal.as_str()))?;
    let value = molten_preserves_shell::record("fabric-direct-stream-cleanup-v1", vec![
        molten_preserves_shell::string(&request.request_ref),
        molten_preserves_shell::string(contract),
        molten_preserves_shell::string(terminal.as_str()),
        molten_preserves_shell::string("local-connection-close-observed"),
    ]);
    let cleanup_evidence_ref = molten_preserves_shell::canonical_hash(&value).map_err(port_error)?;
    debug_assert!(!cleanup_evidence_ref.is_empty());
    debug_assert!(!contract.is_empty());
    apply_session(state, CrossProcessSessionCommand::CompleteCleanup { cleanup_evidence_ref })
        .map_err(|terminal| molten_transport_fabric::fabric::BoundaryError::transport(terminal.as_str()))
}

pub(super) async fn refuse_excess(endpoint: &iroh::Endpoint) {
    while let Some(incoming) = endpoint.accept().await {
        incoming.refuse();
        tokio::task::yield_now().await;
    }
}
