use super::*;

impl IrohAdapter {
    // r[impl molten.fabric_transport.live_sim_parity]
    pub fn new(profile: Profile) -> molten_node_host::error::Result<Self> {
        if profile.profile.adapter_kind != TransportAdapterKind::IrohLive {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "Iroh transport adapter requires an iroh-live profile",
            ));
        }
        Ok(Self {
            profile,
            state: TransportState::new(),
            latest_evidence_ref: None,
        })
    }

    pub fn state(&self) -> &TransportState {
        &self.state
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    pub fn status(&self) -> molten_node_host::error::Result<StatusReadback> {
        status_readback(&self.profile, &self.state, self.latest_evidence_ref.as_deref())
    }

    fn execute(&mut self, command: &TransportCommand) -> molten_node_host::error::Result<Transition> {
        let transition = apply_transport_command(&self.profile.profile, &self.state, command)
            .map_err(|issues| adapter_validation_error("Iroh transport command", &issues))?;
        self.apply_transition(transition)
    }

    fn apply_transition(&mut self, transition: TransportTransition) -> molten_node_host::error::Result<Transition> {
        let canonical = crate::transition(&self.profile, transition)?;
        self.state = canonical.state.clone();
        self.latest_evidence_ref = Some(canonical.transition_ref.clone());
        Ok(canonical)
    }

    // r[impl molten.modularity.fabric_boundary.adapters.transport_error]
    // r[impl molten.fabric_transport.live_sim_parity]
    // r[impl molten.fabric_transport.flow_control]
    pub async fn live_loopback_frame(
        &mut self,
        input: LoopbackFrameInput<'_>,
    ) -> molten_node_host::error::Result<LiveIrohLoopbackResult> {
        let LoopbackFrameInput {
            session_id,
            stream_id,
            operation_id,
            alpn,
            payload,
            observed_tick,
        } = input;
        let payload_bytes = u64::try_from(payload.len()).map_err(|_| {
            molten_node_host::error::Failure::invalid_harness("live Iroh payload size does not fit u64")
        })?;
        let payload_ref = blake3_ref(payload);
        validate_outer_frame(
            &self.profile.profile,
            molten_core::fabric_transport::OuterFrameRefs {
                declared_ref: &payload_ref,
                actual_ref: &payload_ref,
            },
            payload_bytes,
        )
        .map_err(|issues| adapter_validation_error("live Iroh outer frame", &issues))?;
        let send = TransportCommand::SendFrame {
            operation_id: operation_id.to_string(),
            session_id: session_id.clone(),
            stream_id: stream_id.clone(),
            payload_ref: payload_ref.clone(),
            payload_bytes,
            observed_tick,
        };
        let submitted = self.execute(&send)?;
        if submitted.decision != TransportTransitionDecision::Applied {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "live Iroh frame was backpressured before adapter I/O",
            ));
        }

        let network = run_iroh_loopback(alpn, payload, self.profile.profile.limits.max_frame_bytes).await;
        let (echoed, remote_transport_identity_ref) = match network {
            Ok(result) => result,
            Err(error) => {
                self.fail_loopback_session(operation_id, &session_id, TransportFailureClass::AdapterFailure)?;
                return Err(error);
            }
        };
        if echoed != payload {
            self.fail_loopback_session(operation_id, &session_id, TransportFailureClass::MalformedInput)?;
            return Err(molten_node_host::error::Failure::invalid_harness("live Iroh loopback payload mismatch"));
        }
        let echoed_payload_ref = blake3_ref(&echoed);
        let acknowledged = self.execute(&TransportCommand::AcknowledgeFrame {
            operation_id: operation_id.to_string(),
            session_id: session_id.clone(),
            stream_id: stream_id.clone(),
            payload_bytes,
        })?;
        debug_assert_eq!(echoed_payload_ref, payload_ref);
        debug_assert!(!remote_transport_identity_ref.is_empty());
        Ok(LiveIrohLoopbackResult {
            submitted,
            acknowledged,
            echoed_payload_ref,
            remote_transport_identity_ref,
        })
    }

    fn fail_loopback_session(
        &mut self,
        operation_id: &str,
        session_id: &ScopedTransportId,
        class: TransportFailureClass,
    ) -> molten_node_host::error::Result<()> {
        let _failure_evidence = self.execute(&TransportCommand::FailSession {
            operation_id: operation_id.to_string(),
            session_id: session_id.clone(),
            class,
            delivery_definitive: false,
        })?;
        Ok(())
    }
}

// r[impl molten.modularity.fabric_boundary.adapters.transport_error]
impl TransportCommandShell for IrohAdapter {
    fn profile_id(&self) -> &str {
        &self.profile.profile.profile_id
    }

    fn execute_command(
        &mut self,
        command: &TransportCommand,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Transition> {
        map_port_result(self.execute(command))
    }
}

pub(super) async fn run_iroh_loopback(
    alpn: &str,
    payload: &[u8],
    max_frame_bytes: u64,
) -> molten_node_host::error::Result<(Vec<u8>, String)> {
    let timeout = std::time::Duration::from_secs(LIVE_LOOPBACK_TIMEOUT_SECONDS);
    let lookup = iroh::address_lookup::memory::MemoryLookup::new();
    let alpn_bytes = alpn.as_bytes().to_vec();
    let server = bind_loopback_endpoint(&lookup, &alpn_bytes).await?;
    let client = bind_loopback_endpoint(&lookup, &alpn_bytes).await?;
    lookup.add_endpoint_info(server.addr());
    lookup.add_endpoint_info(client.addr());

    let server_task = tokio::spawn(echo_one_stream(server.clone(), timeout, max_frame_bytes));

    let client_result = async {
        let connection = tokio::time::timeout(timeout, client.connect(server.addr(), &alpn_bytes))
            .await
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("live Iroh connect timed out"))?
            .map_err(|error| {
                molten_node_host::error::Failure::invalid_harness_context("live Iroh transport failed", error)
            })?;
        let (mut send, mut receive) = tokio::time::timeout(timeout, connection.open_bi())
            .await
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("live Iroh stream open timed out"))?
            .map_err(|error| {
                molten_node_host::error::Failure::invalid_harness_context("live Iroh transport failed", error)
            })?;
        write_bounded_frame(&mut send, payload, max_frame_bytes, timeout)
            .await
            .map_err(|failure| in_loopback_phase("client write", failure))?;
        let echoed = read_bounded_frame(&mut receive, max_frame_bytes, timeout)
            .await
            .map_err(|failure| in_loopback_phase("client echo read", failure))?;
        connection.close(IROH_CLOSE_CODE.into(), IROH_CLOSE_REASON);
        Ok::<_, molten_node_host::error::Failure>(echoed)
    }
    .await;

    let server_result = server_task.await.map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("live Iroh server task failed: {error}"))
    })?;
    client.close().await;
    server.close().await;
    let echoed = client_result?;
    let (received, remote_transport_identity_ref) = server_result?;
    if received != payload {
        return Err(molten_node_host::error::Failure::invalid_harness("live Iroh server observed a different frame"));
    }
    debug_assert_eq!(received, payload);
    debug_assert!(!remote_transport_identity_ref.is_empty());
    Ok((echoed, remote_transport_identity_ref))
}

pub(super) async fn bind_loopback_endpoint(
    lookup: &iroh::address_lookup::memory::MemoryLookup,
    alpn_bytes: &[u8],
) -> molten_node_host::error::Result<iroh::Endpoint> {
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .address_lookup(lookup.clone())
        .alpns(vec![alpn_bytes.to_vec()])
        .bind()
        .await
        .map_err(|error| molten_node_host::error::Failure::invalid_harness_context("live Iroh transport failed", error))
}

/// Accepts one connection and one bidirectional stream, echoes the length-prefixed bounded frame,
/// and waits for the peer to close. Framing is the cross-process shell's: an over-bound or zero
/// length is refused before allocation, and a short or trailing payload is refused.
// r[impl molten.fabric_transport.flow_control]
pub(super) async fn echo_one_stream(
    server_endpoint: iroh::Endpoint,
    timeout: std::time::Duration,
    max_frame_bytes: u64,
) -> molten_node_host::error::Result<(Vec<u8>, String)> {
    let incoming = tokio::time::timeout(timeout, server_endpoint.accept())
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("live Iroh accept timed out"))?
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("live Iroh endpoint closed before accept"))?;
    let connection = tokio::time::timeout(timeout, incoming)
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("live Iroh handshake timed out"))?
        .map_err(|error| {
            molten_node_host::error::Failure::invalid_harness_context("live Iroh transport failed", error)
        })?;
    let remote_transport_identity_ref = blake3_ref(connection.remote_id().to_string().as_bytes());
    let (mut send, mut receive) = tokio::time::timeout(timeout, connection.accept_bi())
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("live Iroh stream accept timed out"))?
        .map_err(|error| {
            molten_node_host::error::Failure::invalid_harness_context("live Iroh transport failed", error)
        })?;
    let received = read_bounded_frame(&mut receive, max_frame_bytes, timeout)
        .await
        .map_err(|failure| in_loopback_phase("server read", failure))?;
    write_bounded_frame(&mut send, &received, max_frame_bytes, timeout)
        .await
        .map_err(|failure| in_loopback_phase("server echo write", failure))?;
    tokio::time::timeout(timeout, connection.closed())
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("live Iroh peer close timed out"))?;
    debug_assert!(received.len() as u64 <= max_frame_bytes);
    debug_assert!(!remote_transport_identity_ref.is_empty());
    Ok((received, remote_transport_identity_ref))
}

/// Name the loopback phase on a shared frame-helper failure, keeping its failure class.
pub(super) fn in_loopback_phase(
    phase: &str,
    failure: molten_node_host::error::Failure,
) -> molten_node_host::error::Failure {
    if let molten_node_host::error::Failure::InvalidHarness(message) = &failure {
        return molten_node_host::error::Failure::invalid_harness(format!("live loopback {phase}: {message}"));
    }
    failure
}

pub(super) fn command_session_id(command: &TransportCommand) -> Option<&ScopedTransportId> {
    match command {
        TransportCommand::OpenSession { session_id, .. }
        | TransportCommand::OpenStream { session_id, .. }
        | TransportCommand::SendFrame { session_id, .. }
        | TransportCommand::ReceiveFrame { session_id, .. }
        | TransportCommand::AcknowledgeFrame { session_id, .. }
        | TransportCommand::SendDatagram { session_id, .. }
        | TransportCommand::CompleteDatagram { session_id, .. }
        | TransportCommand::GrantCredit { session_id, .. }
        | TransportCommand::HalfCloseStream { session_id, .. }
        | TransportCommand::CloseStream { session_id, .. }
        | TransportCommand::CloseSession { session_id, .. }
        | TransportCommand::FailSession { session_id, .. } => Some(session_id),
        TransportCommand::Cancel { target, .. } => match target {
            CancelTarget::Session(session_id) | CancelTarget::Stream { session_id, .. } => Some(session_id),
        },
        TransportCommand::Register { .. }
        | TransportCommand::TransferOwnership { .. }
        | TransportCommand::BeginDrain { .. }
        | TransportCommand::CleanupListener { .. } => None,
    }
}

pub(super) fn blake3_ref(bytes: &[u8]) -> String {
    format!("blake3:{}", blake3::hash(bytes).to_hex())
}

pub(super) fn adapter_validation_error(label: &str, issues: &impl std::fmt::Debug) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label} denied: {issues:?}"))
}
