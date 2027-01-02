use super::*;

/// Bound on the Iroh binds one client endpoint (re)build attempts before it fails.
pub const MAX_CLIENT_ENDPOINT_BINDS: u32 = 16;
/// Pause between client endpoint bind attempts, so aborted endpoint tasks can release the socket.
pub(in crate::cross_process::quic) const CLIENT_ENDPOINT_REBIND_PAUSE: std::time::Duration =
    std::time::Duration::from_millis(20);

/// A node's outbound Iroh endpoint, bound once to its explicit client address and reused by every
/// exchange. Each exchange dials its own connection and closes only that connection, so a dial to a
/// stopped peer never tears down, or makes the next dial rebind, the socket every outbound exchange
/// egresses from. An endpoint found closed is rebuilt, with a bounded bind retry, on the next
/// exchange. Clones share the one endpoint, so exchanges to distinct peers run concurrently from
/// that socket.
#[derive(Clone)]
pub struct ClientEndpoint {
    pub(in crate::cross_process::quic) bind_addr: std::net::SocketAddr,
    pub(in crate::cross_process::quic) capability: EndpointCapability,
    pub(in crate::cross_process::quic) relay_policy: molten_transport_fabric::transport::MeshRelayPolicy,
    pub(in crate::cross_process::quic) endpoint: std::sync::Arc<tokio::sync::Mutex<Option<iroh::Endpoint>>>,
}

impl std::fmt::Debug for ClientEndpoint {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IrohClientEndpoint")
            .field("bind_addr", &self.bind_addr)
            .field("capability", &self.capability)
            .field("relay_policy", &self.relay_policy)
            .field("is_bound", &self.endpoint.try_lock().ok().map(|endpoint| endpoint.is_some()))
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ExchangeDisposition {
    Completed,
    Aborted,
}

impl ClientEndpoint {
    /// An unbound client endpoint for one capability and explicit loopback client address. The
    /// first exchange binds it.
    pub fn new(
        bind_addr: std::net::SocketAddr,
        capability: EndpointCapability,
    ) -> molten_node_host::error::Result<Self> {
        Self::with_relay_policy(bind_addr, capability, molten_transport_fabric::transport::MeshRelayPolicy::Disabled)
    }

    /// An unbound client endpoint with an explicit, validated
    /// [`molten_transport_fabric::transport::MeshRelayPolicy`].
    pub fn with_relay_policy(
        bind_addr: std::net::SocketAddr,
        capability: EndpointCapability,
        relay_policy: molten_transport_fabric::transport::MeshRelayPolicy,
    ) -> molten_node_host::error::Result<Self> {
        molten_preserves_shell::validate_content_ref(capability.capability_ref())?;
        let _validated = relay_policy.validate()?;
        if !capability.permits_client_bind(bind_addr) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "cross-process Iroh client requires an explicit loopback bind or its admitted unicast bind",
            ));
        }
        Ok(Self {
            bind_addr,
            capability,
            relay_policy,
            endpoint: std::sync::Arc::new(tokio::sync::Mutex::new(None)),
        })
    }

    pub const fn bind_addr(&self) -> std::net::SocketAddr {
        self.bind_addr
    }

    /// The validated relay roaming policy configured on this client endpoint.
    pub const fn relay_policy(&self) -> &molten_transport_fabric::transport::MeshRelayPolicy {
        &self.relay_policy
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
    ) -> molten_node_host::error::Result<FrameEvidence> {
        self.bind(timeout).await?.dial(input, payload, timeout).await?.exchange(payload, timeout).await
    }

    /// The local first step of [`Self::exchange_frame`]: the bound endpoint, bound now within
    /// `timeout` when none is bound or the bound one closed. A caller can bound the dial that
    /// follows apart from this local bind.
    pub async fn bind(&self, timeout: std::time::Duration) -> molten_node_host::error::Result<BoundClient> {
        Ok(BoundClient {
            client: self.clone(),
            endpoint: self.ready_endpoint(timeout).await?,
        })
    }

    /// Drop `endpoint` from the binding once it closed, so the next exchange rebuilds it.
    pub(in crate::cross_process::quic) async fn forget_closed_endpoint(&self, endpoint: &iroh::Endpoint) {
        if endpoint.is_closed() {
            let mut bound = self.endpoint.lock().await;
            if bound.as_ref().is_some_and(iroh::Endpoint::is_closed) {
                *bound = None;
            }
        }
    }

    /// The bound endpoint, or a new one when none is bound or the bound one closed. The lock
    /// serializes rebuilds, so concurrent exchanges never bind the address twice.
    async fn ready_endpoint(&self, timeout: std::time::Duration) -> molten_node_host::error::Result<iroh::Endpoint> {
        let mut bound = self.endpoint.lock().await;
        if let Some(endpoint) = bound.as_ref().filter(|endpoint| !endpoint.is_closed()) {
            return Ok(endpoint.clone());
        }
        *bound = None;
        let endpoint = bind_client_endpoint(self.bind_addr, &self.capability, &self.relay_policy, timeout).await?;
        *bound = Some(endpoint.clone());
        Ok(endpoint)
    }

    /// Release the endpoint without holding the caller past `budget`. A completed exchange closes
    /// gracefully so its peer sees the close; the close runs to completion in its own task (Iroh
    /// bounds it by its probe timeout, and cancelling it midway would leak its tasks). A failed
    /// exchange has nothing worth draining: dropping an endpoint that never started closing aborts
    /// its tasks, and the next bind of the same address retries until they let go of it.
    pub async fn release(self, disposition: ExchangeDisposition, budget: std::time::Duration) {
        let Some(endpoint) = self.endpoint.lock().await.take() else {
            return;
        };
        if matches!(disposition, ExchangeDisposition::Completed) {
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
pub(in crate::cross_process::quic) async fn bind_client_endpoint(
    bind_addr: std::net::SocketAddr,
    capability: &EndpointCapability,
    relay_policy: &molten_transport_fabric::transport::MeshRelayPolicy,
    timeout: std::time::Duration,
) -> molten_node_host::error::Result<iroh::Endpoint> {
    let mut last_failure = String::from("the bind deadline passed during the first attempt");
    let attempts = async {
        for attempt in 1..=MAX_CLIENT_ENDPOINT_BINDS {
            match bind_client_endpoint_once(bind_addr, capability, relay_policy).await {
                Ok(endpoint) => return Some(endpoint),
                Err(failure) => last_failure = format!("attempt {attempt}: {failure}"),
            }
            tokio::time::sleep(CLIENT_ENDPOINT_REBIND_PAUSE).await;
        }
        None
    };
    let bound = tokio::time::timeout(timeout, attempts).await;
    debug_assert!(!last_failure.is_empty());
    debug_assert!(MAX_CLIENT_ENDPOINT_BINDS > 0);
    bound.ok().flatten().ok_or_else(|| {
        molten_node_host::error::Failure::classified(
            molten_node_host::error::FailureClass::TransportFailure,
            format!("cross-process client endpoint could not bind {bind_addr}: {last_failure}"),
        )
    })
}

pub(in crate::cross_process::quic) async fn bind_client_endpoint_once(
    bind_addr: std::net::SocketAddr,
    capability: &EndpointCapability,
    relay_policy: &molten_transport_fabric::transport::MeshRelayPolicy,
) -> molten_node_host::error::Result<iroh::Endpoint> {
    let relay_mode = resolve_iroh_relay_mode(relay_policy)?;
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(relay_mode)
        .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
        .clear_ip_transports()
        .bind_addr(bind_addr)
        .map_err(error)?
        .secret_key(capability.secret_key.clone())
        .bind()
        .await
        .map_err(error)
}

pub(in crate::cross_process::quic) fn plan_client_session(
    input: &ClientInput,
    payload: &[u8],
) -> molten_node_host::error::Result<(EndpointDialPlan, CrossProcessSessionState)> {
    let dial_plan = admit_endpoint_import(
        &input.profile.profile,
        &input.protocol,
        &input.endpoint.descriptor,
        &input.expected,
        input.admission,
    )
    .map_err(|issues| validation_error("cross-process endpoint import", &issues))?;
    let payload_bytes = u64::try_from(payload.len()).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("cross-process payload size does not fit u64")
    })?;
    if payload_bytes == 0 || payload_bytes > dial_plan.resources.max_frame_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness(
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
    debug_assert!(payload_bytes > 0);
    debug_assert!(payload_bytes <= dial_plan.resources.max_frame_bytes);
    Ok((dial_plan, session))
}

pub(in crate::cross_process::quic) fn finish_client_exchange(
    input: &ClientInput,
    session: CrossProcessSessionState,
    network: molten_node_host::error::Result<ClientNetworkFrame>,
) -> molten_node_host::error::Result<FrameEvidence> {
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
    evidence.cleanup_evidence_ref = cleanup_ref(
        CleanupIdentityRefs {
            identity_ref: &evidence.cleanup_evidence_ref,
            descriptor_ref: &input.endpoint.descriptor_ref,
        },
        input.protocol.generation,
    );
    debug_assert_eq!(evidence.role, EndpointParticipantRole::Client);
    debug_assert!(!evidence.cleanup_evidence_ref.is_empty());
    Ok(evidence)
}
