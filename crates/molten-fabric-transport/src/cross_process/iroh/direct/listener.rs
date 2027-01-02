use super::*;

impl Acceptor {
    // r[impl molten.fabric_transport.direct_lan]
    // r[impl molten.fabric_transport.receive_gate]
    pub async fn bind(config: Config) -> molten_transport_fabric::fabric::BoundaryResult<Self> {
        validate_direct_stream_bounds(&config.listener.profile.profile, &config.listener.protocol, &config.bounds)
            .map_err(|issue| molten_transport_fabric::fabric::BoundaryError::malformed(issue.code()))?;
        validate_bind(config.listener.bind_addr)?;
        if config.peer.remote_role != EndpointParticipantRole::Client {
            return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
                "direct listener requires the client peer role",
            ));
        }
        if config.peer.peer_context_ref != config.listener.expected_peer_context_ref {
            return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
                DirectStreamIssue::WrongContext.code(),
            ));
        }
        config.peer.endpoint_id.parse::<iroh::EndpointId>().map_err(port_error)?;
        let gate = ReceiveGate::new(config.receive_budget)
            .map_err(|deny| molten_transport_fabric::fabric::BoundaryError::malformed(deny.code()))?;
        let initial_tick = config.listener.observed_tick;
        let inner = Listener::bind_admitted(config.listener, Some(&config.bounds)).await.map_err(port_error)?;
        debug_assert_eq!(config.peer.remote_role, EndpointParticipantRole::Client);
        debug_assert!(inner.state.is_ready());
        Ok(Self {
            inner,
            peer: config.peer,
            bounds: config.bounds,
            gate,
            clock_origin: (config.clock)(),
            clock: config.clock,
            initial_tick,
        })
    }

    pub fn handoff(&self) -> &Endpoint {
        self.inner.handoff()
    }

    pub fn begin_drain(&mut self) -> molten_transport_fabric::fabric::BoundaryResult<()> {
        self.begin_drain_with_reason(ListenerDrainReason::OperatorRequest)
    }

    pub fn begin_drain_with_reason(
        &mut self,
        reason: ListenerDrainReason,
    ) -> molten_transport_fabric::fabric::BoundaryResult<()> {
        self.inner.state =
            apply_cross_process_listener_command(&self.inner.state, &CrossProcessListenerCommand::BeginDrain {
                reason,
            })
            .map_err(|issues| {
                molten_transport_fabric::fabric::BoundaryError::malformed(format!("direct drain denied: {issues:?}"))
            })?
            .next;
        self.inner.endpoint.set_alpns(Vec::new());
        Ok(())
    }

    /// No hidden task or pending transfer queue: the mutable listener reserves
    /// its one admitted connection until terminal is_cleanup. Other services retain
    /// their own independent executor/control-plane budgets.
    pub async fn accept_proxy<S: ProtectedSocketService>(
        &mut self,
        request: DirectStreamRequest,
        service: &mut S,
        mut cancel: tokio::sync::watch::Receiver<bool>,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Evidence> {
        validate_request(&request, &self.inner.protocol)?;
        let started = (self.clock)();
        let contract = contract_ref(&self.inner.profile, &self.inner.protocol, &self.bounds)?;
        let mut accept_state = AcceptState::default();
        let total_timeout = std::time::Duration::from_millis(self.bounds.total_timeout_ms);
        let runtime = self.run_accept_exchange(&request, &contract, service, &mut accept_state);
        let terminal = tokio::select! {
            biased;
            _ = cancellation(&mut cancel) => DirectStreamTerminal::Cancelled,
            result = tokio::time::timeout(total_timeout, runtime) => {
                match result { Ok(Ok(())) => DirectStreamTerminal::Clean, Ok(Err(terminal)) => terminal,
                    Err(_) => DirectStreamTerminal::Timeout }
            }
        };
        self.finalize_accept_proxy(started, &request, &contract, terminal, accept_state).await
    }

    async fn run_accept_exchange<S: ProtectedSocketService>(
        &mut self,
        request: &DirectStreamRequest,
        contract: &str,
        service: &mut S,
        state: &mut AcceptState,
    ) -> Result<(), DirectStreamTerminal> {
        let gated = self.accept_and_gate_peer(state).await?;
        let connection = state.connection.as_ref().ok_or(DirectStreamTerminal::Disconnected)?;
        debug_assert!(state.is_reserved);
        debug_assert!(!contract.is_empty());
        let (mut send, mut receive) = connection.accept_bi().await.map_err(connection_error)?;
        let operation = exchange(
            Exchange {
                send: &mut send,
                receive: &mut receive,
                gated,
                peer: &self.peer,
                protocol: &self.inner.protocol,
                bounds: &self.bounds,
                request,
                contract,
                descriptor: &self.inner.endpoint_artifact.descriptor,
            },
            service,
            &mut state.progress,
            &mut state.session,
        );
        tokio::select! {
            result = operation => result,
            _ = refuse_excess(&self.inner.endpoint) => Err(DirectStreamTerminal::Disconnected),
        }
    }

    async fn accept_and_gate_peer(&mut self, state: &mut AcceptState) -> Result<GatedInbound, DirectStreamTerminal> {
        if !self.inner.state.is_ready() {
            return Err(DirectStreamTerminal::Denied);
        }
        let incoming = self.inner.endpoint.accept().await.ok_or(DirectStreamTerminal::Disconnected)?;
        let iroh::endpoint::IncomingAddr::Ip(address) = incoming.remote_addr() else {
            incoming.refuse();
            return Err(DirectStreamTerminal::Denied);
        };
        let source = ReceiveSource::from(address.ip());
        self.inner.state =
            apply_cross_process_listener_command(&self.inner.state, &CrossProcessListenerCommand::AcceptSession {
                callback_generation: self.inner.protocol.generation,
            })
            .map_err(|_| DirectStreamTerminal::Denied)?
            .next;
        state.is_reserved = true;
        // Full handshake only. Never into_0rtt or a replayable early stream.
        let accepted = incoming.await.map_err(|_| DirectStreamTerminal::Disconnected)?;
        state.actual_peer = Some(accepted.remote_id().to_string());
        state.connection = Some(accepted);
        state.path = observe_path(state.connection.as_ref().ok_or(DirectStreamTerminal::Disconnected)?)?;
        let connection = state.connection.as_ref().ok_or(DirectStreamTerminal::Disconnected)?;
        let elapsed = elapsed_ms(self.clock_origin, (self.clock)()).map_err(|_| DirectStreamTerminal::OverBound)?;
        let now = self.initial_tick.checked_add(elapsed).ok_or(DirectStreamTerminal::Denied)?;
        let gated = self
            .gate
            .admit_inbound(
                source,
                observation(connection, &self.peer, &self.inner.protocol, EndpointParticipantRole::Client),
                now,
            )
            .map_err(|deny| {
                state.progress.deny_code = Some(deny.code());
                DirectStreamTerminal::Denied
            })?;
        validate_direct_peer(&gated, &self.peer, &self.inner.protocol, DirectSessionState::Established).map_err(
            |issue| {
                state.progress.deny_code = Some(issue.code());
                DirectStreamTerminal::Denied
            },
        )?;
        debug_assert!(state.is_reserved);
        debug_assert!(state.actual_peer.is_some());
        Ok(gated)
    }

    async fn finalize_accept_proxy(
        &mut self,
        started: std::time::Instant,
        request: &DirectStreamRequest,
        contract: &str,
        terminal: DirectStreamTerminal,
        mut state: AcceptState,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Evidence> {
        let is_reset = terminal != DirectStreamTerminal::Clean && state.connection.is_some();
        let grace = std::time::Duration::from_millis(self.bounds.cleanup_timeout_ms);
        let mut is_cleanup = true;
        if let Some(connection) = &state.connection {
            connection.close(if is_reset { 1_u8 } else { 0_u8 }.into(), b"direct-stream-terminal");
            is_cleanup = tokio::time::timeout(grace, connection.closed()).await.is_ok();
        } else if state.is_reserved {
            // A cancelled handshake has no authenticated connection handle to
            // observe. Close the owning endpoint, rather than inventing cleanup
            // from merely dropping a handshake future or silently rebinding it.
            is_cleanup = tokio::time::timeout(grace, self.inner.endpoint.close()).await.is_ok();
            self.begin_drain_with_reason(ListenerDrainReason::AdapterFailure)?;
        }
        if !is_cleanup && self.inner.state.is_ready() {
            self.begin_drain_with_reason(ListenerDrainReason::AdapterFailure)?;
        }
        if is_cleanup && state.is_reserved {
            self.inner.finish_listener_session().map_err(port_error)?;
        }
        if is_cleanup {
            finish_session(&mut state.session, terminal, request, contract)?;
        }
        debug_assert!(!contract.is_empty());
        if terminal == DirectStreamTerminal::Clean {
            debug_assert!(!is_reset);
        }
        evidence::build(evidence::Input {
            descriptor_ref: &self.inner.endpoint_artifact.descriptor_ref,
            request,
            peer: &self.peer,
            actual_peer: state.actual_peer.as_deref(),
            contract_ref: contract,
            progress: &state.progress,
            terminal,
            path: state.path,
            duration_ms: elapsed_ms(started, (self.clock)())?,
            is_reset,
            is_cleanup,
        })
    }

    pub async fn drain_and_close(
        self,
        reason: ListenerDrainReason,
    ) -> molten_transport_fabric::fabric::BoundaryResult<ListenerCleanup> {
        let grace = std::time::Duration::from_millis(self.bounds.cleanup_timeout_ms);
        tokio::time::timeout(grace, async move {
            if self.inner.state.phase == CrossProcessListenerPhase::Draining {
                self.inner.close_draining(reason).await.map_err(port_error)
            } else {
                self.inner.drain_and_close(reason).await.map_err(port_error)
            }
        })
        .await
        .map_err(|_| molten_transport_fabric::fabric::BoundaryError::Timeout {
            message: "direct listener cleanup deadline elapsed".to_owned(),
        })?
    }
}

struct AcceptState {
    progress: Progress,
    session: Option<CrossProcessSessionState>,
    connection: Option<iroh::endpoint::Connection>,
    actual_peer: Option<String>,
    path: DirectStreamPath,
    is_reserved: bool,
}

impl Default for AcceptState {
    fn default() -> Self {
        Self {
            progress: Progress::default(),
            session: None,
            connection: None,
            actual_peer: None,
            path: DirectStreamPath::Unavailable,
            is_reserved: false,
        }
    }
}
