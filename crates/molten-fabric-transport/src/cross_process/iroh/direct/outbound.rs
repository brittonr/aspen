use super::*;

fn validate_inputs(outbound: &Outbound) -> molten_transport_fabric::fabric::BoundaryResult<()> {
    let Outbound {
        input,
        peer,
        bounds,
        request,
        ..
    } = outbound;
    validate_direct_stream_bounds(&input.profile.profile, &input.protocol, bounds)
        .map_err(|issue| molten_transport_fabric::fabric::BoundaryError::malformed(issue.code()))?;
    validate_bind(input.bind_addr)?;
    validate_request(request, &input.protocol)?;
    if peer.remote_role != EndpointParticipantRole::Listener {
        return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
            "direct client requires listener peer role",
        ));
    }
    peer.endpoint_id.parse::<iroh::EndpointId>().map_err(port_error)?;
    debug_assert_eq!(peer.remote_role, EndpointParticipantRole::Listener);
    debug_assert!(!input.bind_addr.ip().is_unspecified());
    Ok(())
}

// r[impl molten.fabric_transport.direct_lan]
pub async fn proxy<S: ProtectedSocketService>(
    outbound: Outbound,
    service: &mut S,
    mut cancel: tokio::sync::watch::Receiver<bool>,
) -> molten_transport_fabric::fabric::BoundaryResult<Evidence> {
    validate_inputs(&outbound)?;
    let Outbound {
        input,
        peer,
        bounds,
        request,
        clock,
    } = outbound;
    let started = clock();
    let contract = contract_ref(&input.profile, &input.protocol, &bounds)?;
    let (mut progress, mut session) = (Progress::default(), None);
    let descriptor_ref = input.endpoint.descriptor_ref;
    let mut state = DialState::default();
    let dial_input = Dial {
        profile: input.profile,
        protocol: input.protocol,
        capability: input.capability,
        bind_addr: input.bind_addr,
        descriptor: input.endpoint.descriptor,
        expected: input.expected,
        admission: input.admission,
        peer: &peer,
        bounds: &bounds,
        request: &request,
        contract: &contract,
    };
    let runtime = dial(dial_input, service, &mut progress, &mut session, &mut state);
    let timeout = std::time::Duration::from_millis(bounds.total_timeout_ms);
    let terminal = tokio::select! {
        biased;
        _ = cancellation(&mut cancel) => DirectStreamTerminal::Cancelled,
        result = tokio::time::timeout(timeout, runtime) => match result {
            Ok(Ok(())) => DirectStreamTerminal::Clean,
            Ok(Err(terminal)) => terminal,
            Err(_) => DirectStreamTerminal::Timeout,
        },
    };
    let is_reset = terminal != DirectStreamTerminal::Clean && state.connection.is_some();
    let is_cleanup = close_dial_state(&mut state, bounds.cleanup_timeout_ms, is_reset).await;
    if is_cleanup {
        finish_session(&mut session, terminal, &request, &contract)?;
    }
    debug_assert!(!contract.is_empty());
    debug_assert!(!descriptor_ref.is_empty());
    evidence::build(evidence::Input {
        descriptor_ref: &descriptor_ref,
        request: &request,
        peer: &peer,
        actual_peer: state.actual_peer.as_deref(),
        contract_ref: &contract,
        progress: &progress,
        terminal,
        path: state.path,
        duration_ms: elapsed_ms(started, clock())?,
        is_reset,
        is_cleanup,
    })
}

pub(super) struct DialState {
    connection: Option<iroh::endpoint::Connection>,
    endpoint: Option<iroh::Endpoint>,
    actual_peer: Option<String>,
    path: DirectStreamPath,
}

impl Default for DialState {
    fn default() -> Self {
        Self {
            connection: None,
            endpoint: None,
            actual_peer: None,
            path: DirectStreamPath::Unavailable,
        }
    }
}

pub(super) struct Dial<'a> {
    profile: Profile,
    protocol: ProtocolDescriptor,
    capability: EndpointCapability,
    bind_addr: std::net::SocketAddr,
    descriptor: CrossProcessEndpointDescriptor,
    expected: ExpectedEndpointBinding,
    admission: EndpointAdmissionState,
    peer: &'a DirectPeerBinding,
    bounds: &'a DirectStreamBounds,
    request: &'a DirectStreamRequest,
    contract: &'a str,
}

pub(super) async fn dial<S: ProtectedSocketService>(
    dial: Dial<'_>,
    service: &mut S,
    progress: &mut Progress,
    session: &mut Option<CrossProcessSessionState>,
    state: &mut DialState,
) -> Result<(), DirectStreamTerminal> {
    let Dial {
        profile,
        protocol,
        capability,
        bind_addr,
        descriptor,
        expected,
        admission,
        peer,
        bounds,
        request,
        contract,
    } = dial;
    let plan = admit_endpoint_import(&profile.profile, &protocol, &descriptor, &expected, admission)
        .map_err(|_| DirectStreamTerminal::Denied)?;
    if plan.locators.iter().any(|locator| locator.class != EndpointLocatorClass::Ip) {
        return Err(DirectStreamTerminal::Denied);
    }
    let address = endpoint_addr(&plan).map_err(|_| DirectStreamTerminal::Denied)?;
    let live = bind_endpoint(bind_addr, capability, protocol.alpn.as_bytes(), bounds)
        .await
        .map_err(|_| DirectStreamTerminal::Disconnected)?;
    state.endpoint = Some(live);
    let source = connect_and_select_source(state, address, protocol.alpn.as_bytes()).await?;
    let connection = state.connection.as_ref().ok_or(DirectStreamTerminal::Disconnected)?;
    // Outbound is already pinned to an exact imported endpoint; the same
    // private type still prevents bypassing the authority service contract.
    let mut gate = ReceiveGate::new(ReceiveBudget {
        burst: 1,
        refill_ticks: 1,
        max_sources: 1,
    })
    .map_err(|_| DirectStreamTerminal::Denied)?;
    let gated = gate
        .admit_inbound(source, observation(connection, peer, &protocol, EndpointParticipantRole::Listener), 0)
        .map_err(|deny| {
            progress.deny_code = Some(deny.code());
            DirectStreamTerminal::Denied
        })?;
    validate_direct_peer(&gated, peer, &protocol, DirectSessionState::Established).map_err(|issue| {
        progress.deny_code = Some(issue.code());
        DirectStreamTerminal::Denied
    })?;
    debug_assert!(state.connection.is_some());
    debug_assert!(!contract.is_empty());
    let (mut send, mut receive) = connection.open_bi().await.map_err(connection_error)?;
    exchange(
        Exchange {
            send: &mut send,
            receive: &mut receive,
            gated,
            peer,
            protocol: &protocol,
            bounds,
            request,
            contract,
            descriptor: &descriptor,
        },
        service,
        progress,
        session,
    )
    .await
}

async fn close_dial_state(state: &mut DialState, cleanup_timeout_ms: u64, is_reset: bool) -> bool {
    let grace = std::time::Duration::from_millis(cleanup_timeout_ms);
    let endpoint = state.endpoint.take();
    tokio::time::timeout(grace, async {
        if let Some(connection) = &state.connection {
            // On a clean stream the listener owns connection closure. Keeping
            // this endpoint alive lets its final stream ACK reach the listener
            // before that owner closes; simultaneous closes can discard it.
            if is_reset {
                connection.close(1_u8.into(), b"direct-stream-terminal");
            }
            let _closed = connection.closed().await;
        }
        if let Some(endpoint) = endpoint {
            endpoint.close().await;
        }
    })
    .await
    .is_ok()
}

async fn connect_and_select_source(
    state: &mut DialState,
    address: iroh::EndpointAddr,
    alpn: &[u8],
) -> Result<ReceiveSource, DirectStreamTerminal> {
    let accepted = state
        .endpoint
        .as_ref()
        .ok_or(DirectStreamTerminal::Disconnected)?
        .connect(address, alpn)
        .await
        .map_err(|_| DirectStreamTerminal::Disconnected)?;
    state.actual_peer = Some(accepted.remote_id().to_string());
    state.connection = Some(accepted);
    state.path = observe_path(state.connection.as_ref().ok_or(DirectStreamTerminal::Disconnected)?)?;
    let connection = state.connection.as_ref().ok_or(DirectStreamTerminal::Disconnected)?;
    debug_assert!(state.actual_peer.is_some());
    debug_assert!(!alpn.is_empty());
    connection
        .paths()
        .iter()
        .find_map(|path| {
            if !path.is_selected() {
                return None;
            }
            let iroh::TransportAddr::Ip(address) = path.remote_addr() else {
                return None;
            };
            Some(ReceiveSource::from(address.ip()))
        })
        .ok_or(DirectStreamTerminal::Denied)
}
