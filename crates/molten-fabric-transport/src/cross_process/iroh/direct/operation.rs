use super::*;

pub(super) struct Exchange<'a> {
    pub(super) send: &'a mut iroh::endpoint::SendStream,
    pub(super) receive: &'a mut iroh::endpoint::RecvStream,
    pub(super) gated: GatedInbound,
    pub(super) peer: &'a DirectPeerBinding,
    pub(super) protocol: &'a ProtocolDescriptor,
    pub(super) bounds: &'a DirectStreamBounds,
    pub(super) request: &'a DirectStreamRequest,
    pub(super) contract: &'a str,
    pub(super) descriptor: &'a CrossProcessEndpointDescriptor,
}

pub(super) async fn exchange<S: ProtectedSocketService>(
    exchange: Exchange<'_>,
    service: &mut S,
    progress: &mut Progress,
    session: &mut Option<CrossProcessSessionState>,
) -> Result<(), DirectStreamTerminal> {
    let Exchange {
        send,
        receive,
        gated,
        peer,
        protocol,
        bounds,
        request,
        contract,
        descriptor,
    } = exchange;
    if receive.is_0rtt() {
        progress.deny_code = Some(DirectStreamIssue::EarlyData.code());
        return Err(DirectStreamTerminal::Denied);
    }
    let binding = operation_binding(request, contract).map_err(|_| DirectStreamTerminal::Denied)?;
    let idle = std::time::Duration::from_millis(bounds.idle_timeout_ms);
    let exchange = async {
        send.write_all(&binding).await.map_err(write_error)?;
        let mut remote = [0_u8; 32];
        receive.read_exact(&mut remote).await.map_err(exact_read_error)?;
        if binding != remote {
            return Err(DirectStreamTerminal::Denied);
        }
        Ok(())
    };
    tokio::time::timeout(idle, exchange).await.map_err(|_| DirectStreamTerminal::Timeout)??;
    let role = match peer.remote_role {
        EndpointParticipantRole::Client => EndpointParticipantRole::Listener,
        EndpointParticipantRole::Listener => EndpointParticipantRole::Client,
    };
    *session = Some(establish_session(descriptor, &request.request_ref, role, protocol.generation, &gated)?);
    let authority_ref = service.authorize(gated, request).map_err(|_| DirectStreamTerminal::Denied)?;
    molten_preserves_shell::validate_content_ref(&authority_ref).map_err(|_| DirectStreamTerminal::Denied)?;
    progress.authority_ref = Some(authority_ref.clone());
    let admitted = AdmittedOperation {
        request: request.clone(),
        peer: peer.clone(),
        authority_ref,
    };
    service.check_current(&admitted).map_err(|_| DirectStreamTerminal::Denied)?;
    // An interrupted open can already have affected the protected service,
    // even if it never returned a socket or changed transport byte counters.
    progress.is_open_started = true;
    let socket = open_protected_socket(service, &admitted, idle).await?;
    // The public API never accepts an early-data connection, so no mutation can
    // run before Iroh's authenticated handshake has completed.
    let state = session.as_mut().ok_or(DirectStreamTerminal::Malformed)?;
    debug_assert!(!receive.is_0rtt());
    debug_assert!(progress.is_open_started);
    pump::run(send, receive, socket, pump::Context {
        service,
        admitted: &admitted,
        bounds,
        progress,
        session: state,
    })
    .await
}

fn establish_session(
    descriptor: &CrossProcessEndpointDescriptor,
    request_ref: &str,
    role: EndpointParticipantRole,
    callback_generation: u64,
    gated: &GatedInbound,
) -> Result<CrossProcessSessionState, DirectStreamTerminal> {
    let mut state = plan_cross_process_session(&dial_plan_from_descriptor(descriptor), request_ref, role)
        .map_err(|_| DirectStreamTerminal::Denied)?;
    let begin = match role {
        EndpointParticipantRole::Client => CrossProcessSessionCommand::BeginDial {
            observed_descriptor_ref: descriptor.descriptor_ref.clone(),
            callback_generation,
        },
        EndpointParticipantRole::Listener => CrossProcessSessionCommand::BeginAccept {
            observed_descriptor_ref: descriptor.descriptor_ref.clone(),
            callback_generation,
        },
    };
    apply_session(&mut state, begin)?;
    apply_session(&mut state, CrossProcessSessionCommand::Established {
        observed_peer_context_ref: gated.observation().peer_context_ref.clone(),
        callback_generation,
    })?;
    debug_assert!(!request_ref.is_empty());
    debug_assert!(!descriptor.descriptor_ref.is_empty());
    Ok(state)
}

async fn open_protected_socket<S: ProtectedSocketService>(
    service: &mut S,
    admitted: &AdmittedOperation,
    idle: std::time::Duration,
) -> Result<tokio::net::UnixStream, DirectStreamTerminal> {
    tokio::time::timeout(idle, service.open(admitted))
        .await
        .map_err(|_| DirectStreamTerminal::Timeout)?
        .map_err(|error| match error {
            molten_transport_fabric::fabric::BoundaryError::CapabilityUnavailable { .. } => {
                DirectStreamTerminal::Denied
            }
            molten_transport_fabric::fabric::BoundaryError::Timeout { .. } => DirectStreamTerminal::Timeout,
            molten_transport_fabric::fabric::BoundaryError::Cancelled { .. } => DirectStreamTerminal::Cancelled,
            molten_transport_fabric::fabric::BoundaryError::MalformedObservation { .. }
            | molten_transport_fabric::fabric::BoundaryError::StorageFailure { .. }
            | molten_transport_fabric::fabric::BoundaryError::TransportFailure { .. }
            | molten_transport_fabric::fabric::BoundaryError::UncertainExternalOutcome { .. } => {
                DirectStreamTerminal::Disconnected
            }
        })
}
