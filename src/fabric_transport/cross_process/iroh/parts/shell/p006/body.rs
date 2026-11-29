/// Bound on the Iroh binds one client endpoint (re)build attempts before it fails.
pub const MAX_CLIENT_ENDPOINT_BINDS: u32 = 16;
/// Pause between client endpoint bind attempts, so aborted endpoint tasks can release the socket.
const CLIENT_ENDPOINT_REBIND_PAUSE: std::time::Duration = std::time::Duration::from_millis(20);

/// A node's outbound Iroh endpoint, bound once to its explicit client address and reused by every
/// exchange. Each exchange dials its own connection and closes only that connection, so a dial to a
/// stopped peer never tears down, or makes the next dial rebind, the socket every outbound exchange
/// egresses from. An endpoint found closed is rebuilt, with a bounded bind retry, on the next exchange.
/// Clones share the one endpoint, so exchanges to distinct peers run concurrently from that socket.
#[derive(Clone)]
pub struct ClientEndpoint {
    bind_addr: std::net::SocketAddr,
    capability: EndpointCapability,
    endpoint: std::sync::Arc<tokio::sync::Mutex<Option<iroh::Endpoint>>>,
}

impl std::fmt::Debug for ClientEndpoint {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IrohClientEndpoint")
            .field("bind_addr", &self.bind_addr)
            .field("capability", &self.capability)
            .field("is_bound", &self.endpoint.try_lock().ok().map(|endpoint| endpoint.is_some()))
            .finish()
    }
}

impl ClientEndpoint {
    /// An unbound client endpoint for one capability and explicit loopback client address. The
    /// first exchange binds it.
    pub fn new(bind_addr: std::net::SocketAddr, capability: EndpointCapability) -> crate::error::Result<Self> {
        crate::preserves_rail::validate_content_ref(capability.capability_ref())?;
        if !capability.permits_client_bind(bind_addr) {
            return Err(crate::error::Failure::invalid_harness(
                "cross-process Iroh client requires an explicit loopback bind or its admitted unicast bind",
            ));
        }
        Ok(Self {
            bind_addr,
            capability,
            endpoint: std::sync::Arc::new(tokio::sync::Mutex::new(None)),
        })
    }

    pub const fn bind_addr(&self) -> std::net::SocketAddr {
        self.bind_addr
    }

    /// Whether `input` dials from this endpoint's address with this endpoint's capability.
    pub fn is_bound_input(&self, input: &ClientInput) -> bool {
        input.bind_addr == self.bind_addr
            && input.capability.capability_ref() == self.capability.capability_ref()
            && input.capability.public_endpoint_identity() == self.capability.public_endpoint_identity()
    }

    // r[impl molten.fabric_transport.cross_process_endpoint]
    // r[impl molten.fabric_transport.cross_process_session]
    pub async fn exchange_frame(
        &self,
        input: ClientInput,
        payload: &[u8],
        timeout: std::time::Duration,
    ) -> crate::error::Result<FrameEvidence> {
        validate_client_input(&input, payload)?;
        if !self.is_bound_input(&input) {
            return Err(crate::error::Failure::invalid_harness(
                "cross-process client input is not bound to this client endpoint's address and capability",
            ));
        }
        let (dial_plan, mut session) = plan_client_session(&input, payload)?;
        let endpoint_addr = endpoint_addr(&dial_plan)?;
        let endpoint = match self.ready_endpoint(timeout).await {
            Ok(endpoint) => endpoint,
            Err(failure) => {
                let _failed = finalize_failed_session(session, SessionTerminalClass::AdapterFailure)?;
                return Err(failure);
            }
        };
        let network = run_client_exchange(ClientExchangeInput {
            endpoint: &endpoint,
            endpoint_addr,
            alpn: input.protocol.alpn.as_bytes(),
            session: &mut session,
            request_ref: &input.request_ref,
            payload,
            generation: input.protocol.generation,
            timeout,
        })
        .await;
        if endpoint.is_closed() {
            let mut bound = self.endpoint.lock().await;
            if bound.as_ref().is_some_and(iroh::Endpoint::is_closed) {
                *bound = None;
            }
        }
        finish_client_exchange(&input, session, network)
    }

    /// The bound endpoint, or a new one when none is bound or the bound one closed. The lock
    /// serializes rebuilds, so concurrent exchanges never bind the address twice.
    async fn ready_endpoint(&self, timeout: std::time::Duration) -> crate::error::Result<iroh::Endpoint> {
        let mut bound = self.endpoint.lock().await;
        if let Some(endpoint) = bound.as_ref().filter(|endpoint| !endpoint.is_closed()) {
            return Ok(endpoint.clone());
        }
        *bound = None;
        let endpoint = bind_client_endpoint(self.bind_addr, &self.capability, timeout).await?;
        *bound = Some(endpoint.clone());
        Ok(endpoint)
    }

    /// Release the endpoint without holding the caller past `budget`. A completed exchange closes
    /// gracefully so its peer sees the close; the close runs to completion in its own task (Iroh
    /// bounds it by its probe timeout, and cancelling it midway would leak its tasks). A failed
    /// exchange has nothing worth draining: dropping an endpoint that never started closing aborts
    /// its tasks, and the next bind of the same address retries until they let go of it.
    pub async fn release(self, is_exchanged: bool, budget: std::time::Duration) {
        let Some(endpoint) = self.endpoint.lock().await.take() else {
            return;
        };
        if is_exchanged {
            let closing = tokio::spawn(async move { endpoint.close().await });
            let _closed_in_budget = tokio::time::timeout(budget, closing).await;
        }
    }

    /// Test support: close the bound endpoint, as if it failed underneath the transport.
    #[cfg(test)]
    pub(crate) async fn close_bound_endpoint(&self) {
        if let Some(endpoint) = self.endpoint.lock().await.as_ref() {
            endpoint.close().await;
        }
    }
}

/// Bind the client endpoint, retrying Iroh's own bind within `timeout` and at most
/// `MAX_CLIENT_ENDPOINT_BINDS` times, so a previous endpoint's aborted tasks can release the
/// address. The endpoint accepts no ALPN: it only dials.
async fn bind_client_endpoint(
    bind_addr: std::net::SocketAddr,
    capability: &EndpointCapability,
    timeout: std::time::Duration,
) -> crate::error::Result<iroh::Endpoint> {
    let mut last_failure = String::from("the bind deadline passed during the first attempt");
    let attempts = async {
        for attempt in 1..=MAX_CLIENT_ENDPOINT_BINDS {
            match bind_client_endpoint_once(bind_addr, capability).await {
                Ok(endpoint) => return Some(endpoint),
                Err(failure) => last_failure = format!("attempt {attempt}: {failure}"),
            }
            tokio::time::sleep(CLIENT_ENDPOINT_REBIND_PAUSE).await;
        }
        None
    };
    let bound = tokio::time::timeout(timeout, attempts).await;
    bound.ok().flatten().ok_or_else(|| {
        crate::error::Failure::classified(
            crate::error::FailureClass::TransportFailure,
            format!("cross-process client endpoint could not bind {bind_addr}: {last_failure}"),
        )
    })
}

async fn bind_client_endpoint_once(
    bind_addr: std::net::SocketAddr,
    capability: &EndpointCapability,
) -> crate::error::Result<iroh::Endpoint> {
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
        .clear_ip_transports()
        .bind_addr(bind_addr)
        .map_err(error)?
        .secret_key(capability.secret_key.clone())
        .bind()
        .await
        .map_err(error)
}

fn plan_client_session(
    input: &ClientInput,
    payload: &[u8],
) -> crate::error::Result<(EndpointDialPlan, CrossProcessSessionState)> {
    let dial_plan = admit_endpoint_import(
        &input.profile.profile,
        &input.protocol,
        &input.endpoint.descriptor,
        &input.expected,
        input.admission,
    )
    .map_err(|issues| validation_error("cross-process endpoint import", &issues))?;
    let payload_bytes = u64::try_from(payload.len())
        .map_err(|_| crate::error::Failure::invalid_harness("cross-process payload size does not fit u64"))?;
    if payload_bytes == 0 || payload_bytes > dial_plan.resources.max_frame_bytes {
        return Err(crate::error::Failure::invalid_harness(
            "cross-process client payload exceeds the admitted frame bound",
        ));
    }
    let mut session = plan_cross_process_session(&dial_plan, &input.session_ref, EndpointParticipantRole::Client)
        .map_err(|issues| validation_error("cross-process client session plan", &issues))?;
    session = apply_cross_process_session_command(&session, &CrossProcessSessionCommand::BeginDial {
        observed_descriptor_ref: input.endpoint.descriptor_ref.clone(),
        callback_generation: input.protocol.generation,
    })
    .map_err(|issues| validation_error("cross-process client dial plan", &issues))?
    .next;
    Ok((dial_plan, session))
}

fn finish_client_exchange(
    input: &ClientInput,
    session: CrossProcessSessionState,
    network: crate::error::Result<ClientNetworkFrame>,
) -> crate::error::Result<FrameEvidence> {
    let exchange = match network {
        Ok(exchange) => exchange,
        Err(failure) => {
            let _failed = finalize_failed_session(session, SessionTerminalClass::AdapterFailure)?;
            return Err(failure);
        }
    };
    let mut evidence = finalize_successful_session(SessionCloseInput {
        session,
        role: EndpointParticipantRole::Client,
        descriptor_ref: &input.endpoint.descriptor_ref,
        session_ref: &input.session_ref,
        request_ref: &input.request_ref,
        remote_transport_identity_ref: &exchange.remote_transport_identity_ref,
        frame: exchange.frame,
    })?;
    evidence.cleanup_evidence_ref =
        cleanup_ref(&evidence.cleanup_evidence_ref, &input.endpoint.descriptor_ref, input.protocol.generation);
    Ok(evidence)
}
