use super::*;

pub(super) const MAX_EFFECT_TIMEOUT_SECONDS: u64 = 300;

#[derive(Debug, Clone)]
pub struct IrohClientConfig {
    pub capability: EndpointCapability,
    pub bind_addr: std::net::SocketAddr,
    pub endpoint: Endpoint,
    pub expected: ExpectedEndpointBinding,
    pub admission: EndpointAdmissionState,
    pub timeout: std::time::Duration,
}

pub struct Registered {
    pub(in super::super) control: RegisteredChannelEffectPort<IrohAdapter>,
    pub(in super::super) profile: Profile,
    pub(in super::super) protocol: ProtocolDescriptor,
    pub(in super::super) client: IrohClientConfig,
    pub(in super::super) payloads: std::collections::BTreeMap<String, Vec<u8>>,
    pub(in super::super) queued_payload_bytes: u64,
    pub(in super::super) routed_requests: std::collections::BTreeSet<String>,
    pub(in super::super) latest_frame_evidence: Option<FrameEvidence>,
}

impl Registered {
    // r[impl molten.fabric_transport.cross_process_session]
    // r[impl molten.fabric_transport.distinct_process_evidence]
    pub fn new(
        context: ExtensionContext,
        profile: Profile,
        protocol: ProtocolDescriptor,
        client: IrohClientConfig,
    ) -> molten_node_host::error::Result<Self> {
        validate_client_config(&profile, &protocol, &client)?;
        let adapter = IrohAdapter::new(profile.clone())?;
        let control = RegisteredChannelEffectPort::new(adapter, context, profile.clone())?;
        Ok(Self {
            control,
            profile,
            protocol,
            client,
            payloads: std::collections::BTreeMap::new(),
            queued_payload_bytes: 0,
            routed_requests: std::collections::BTreeSet::new(),
            latest_frame_evidence: None,
        })
    }

    pub fn register(
        &mut self,
        request_ref: String,
        command: TransportCommand,
        payload: Option<Vec<u8>>,
    ) -> molten_node_host::error::Result<()> {
        let admitted_payload =
            admit_registered_payload(&self.profile.profile, &request_ref, &command, payload.as_deref())?;
        if let Some(payload) = &admitted_payload {
            let payload_bytes = u64::try_from(payload.len()).map_err(|_| {
                molten_node_host::error::Failure::invalid_harness("queued payload size does not fit u64")
            })?;
            let next_queued = self.queued_payload_bytes.checked_add(payload_bytes).ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness("queued payload accounting overflow")
            })?;
            let queued_count = u64::try_from(self.payloads.len()).map_err(|_| {
                molten_node_host::error::Failure::invalid_harness("queued payload count does not fit u64")
            })?;
            if queued_count >= self.profile.profile.limits.max_queued_events
                || next_queued > self.profile.profile.limits.max_queued_bytes
            {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "cross-process effect payload queue exceeds the admitted profile",
                ));
            }
        }
        self.control.register(request_ref.clone(), command)?;
        if let Some(payload) = admitted_payload {
            let payload_bytes = u64::try_from(payload.len()).map_err(|_| {
                molten_node_host::error::Failure::invalid_harness("queued payload size does not fit u64")
            })?;
            let prior = self.payloads.insert(request_ref, payload);
            debug_assert!(prior.is_none());
            self.queued_payload_bytes = self.queued_payload_bytes.checked_add(payload_bytes).ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness("queued payload accounting overflow")
            })?;
            debug_assert!(self.queued_payload_bytes <= self.profile.profile.limits.max_queued_bytes);
        }
        Ok(())
    }

    pub fn adapter(&self) -> &IrohAdapter {
        self.control.adapter()
    }

    pub fn latest_frame_evidence(&self) -> Option<&FrameEvidence> {
        self.latest_frame_evidence.as_ref()
    }

    // r[impl molten.fabric_transport.cross_process_session]
    // r[impl molten.fabric_transport.distinct_process_evidence]
    pub fn route_effect(
        &mut self,
        binding: &molten_transport_fabric::fabric::CanonicalPortBinding,
        effect: &molten_core::system_extension::TypedEffectRequest,
    ) -> molten_transport_fabric::fabric::BoundaryResult<ChannelEffectOutput> {
        if self.routed_requests.contains(&effect.request_ref) {
            return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
                "cross-process transport effect request replay denied",
            ));
        }
        // The direct profile's OpenStream owns protected socket work, unlike
        // the control-only setup used by the legacy bounded-frame profiles.
        if self.profile.profile.profile_id == DIRECT_LAN_STREAM_PROFILE
            && matches!(self.control.registered_command(&effect.request_ref)?, TransportCommand::OpenStream { .. })
        {
            return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
                "direct stream effect requires proxy_stream",
            ));
        }
        let (command, submitted) = self.control.execute_effect(binding, effect)?;
        self.routed_requests.insert(effect.request_ref.clone());
        let TransportCommand::SendFrame {
            operation_id,
            session_id,
            stream_id,
            payload_ref,
            payload_bytes,
            ..
        } = command
        else {
            return Ok(output(effect, submitted.transition_ref));
        };
        if submitted.decision != TransportTransitionDecision::Applied {
            self.remove_payload(&effect.request_ref)?;
            return Ok(output(effect, submitted.transition_ref));
        }
        let payload = self.remove_payload(&effect.request_ref)?;
        let exchange = run_exchange(ExchangeInput {
            profile: &self.profile,
            protocol: &self.protocol,
            client: &self.client,
            session_id: &session_id,
            request_ref: &effect.request_ref,
            payload: &payload,
        });
        let evidence = match exchange {
            Ok(evidence) => evidence,
            Err(_error) => {
                return self.fail_route_session(
                    effect,
                    &operation_id,
                    &session_id,
                    TransportFailureClass::AdapterFailure,
                );
            }
        };
        self.latest_frame_evidence = Some(evidence.clone());
        let expected = ExpectedExchange {
            request_ref: &effect.request_ref,
            payload_ref: &payload_ref,
            payload_bytes,
        };
        if !matching_exchange_evidence(&evidence, expected) {
            return self.fail_route_session(effect, &operation_id, &session_id, TransportFailureClass::MalformedInput);
        }
        let acknowledged = self.control.adapter_mut().execute_command(&TransportCommand::AcknowledgeFrame {
            operation_id,
            session_id,
            stream_id,
            payload_bytes,
        })?;
        debug_assert!(self.routed_requests.contains(&effect.request_ref));
        debug_assert_eq!(evidence.payload_bytes, payload_bytes);
        Ok(output(effect, acknowledged.transition_ref))
    }

    fn fail_route_session(
        &mut self,
        effect: &molten_core::system_extension::TypedEffectRequest,
        operation_id: &str,
        session_id: &ScopedTransportId,
        failure_class: TransportFailureClass,
    ) -> molten_transport_fabric::fabric::BoundaryResult<ChannelEffectOutput> {
        let failed = fail_canonical_session(self.control.adapter_mut(), operation_id, session_id, failure_class)
            .map_err(molten_transport_fabric::fabric::BoundaryError::transport)?;
        Ok(output(effect, failed.transition_ref))
    }

    fn remove_payload(&mut self, request_ref: &str) -> molten_transport_fabric::fabric::BoundaryResult<Vec<u8>> {
        let payload = self.payloads.remove(request_ref).ok_or_else(|| {
            molten_transport_fabric::fabric::BoundaryError::malformed(
                "cross-process transport effect payload is not registered",
            )
        })?;
        let payload_bytes = u64::try_from(payload.len()).map_err(|_| {
            molten_transport_fabric::fabric::BoundaryError::malformed("queued payload size does not fit u64")
        })?;
        self.queued_payload_bytes = self.queued_payload_bytes.checked_sub(payload_bytes).ok_or_else(|| {
            molten_transport_fabric::fabric::BoundaryError::malformed("queued payload accounting underflow")
        })?;
        Ok(payload)
    }
}

pub(super) fn validate_client_config(
    profile: &Profile,
    protocol: &ProtocolDescriptor,
    client: &IrohClientConfig,
) -> molten_node_host::error::Result<()> {
    if profile.profile.adapter_kind != TransportAdapterKind::IrohLive {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "cross-process effect port requires an iroh-live profile",
        ));
    }
    if client.timeout.is_zero() || client.timeout > std::time::Duration::from_secs(MAX_EFFECT_TIMEOUT_SECONDS) {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "cross-process effect timeout must be between one nanosecond and {MAX_EFFECT_TIMEOUT_SECONDS} seconds"
        )));
    }
    admit_endpoint_import(&profile.profile, protocol, &client.endpoint.descriptor, &client.expected, client.admission)
        .map_err(|issues| {
            molten_node_host::error::Failure::invalid_harness(format!(
                "cross-process effect endpoint denied: {issues:?}"
            ))
        })?;
    Ok(())
}

pub(super) fn admit_registered_payload(
    profile: &TransportProfile,
    request_ref: &str,
    command: &TransportCommand,
    payload: Option<&[u8]>,
) -> molten_node_host::error::Result<Option<Vec<u8>>> {
    molten_preserves_shell::validate_content_ref(request_ref)?;
    match (command, payload) {
        (
            TransportCommand::SendFrame {
                payload_ref,
                payload_bytes,
                ..
            },
            Some(payload),
        ) => {
            let observed_bytes = u64::try_from(payload.len()).map_err(|_| {
                molten_node_host::error::Failure::invalid_harness("cross-process effect payload size does not fit u64")
            })?;
            if observed_bytes == 0
                || observed_bytes != *payload_bytes
                || observed_bytes > profile.limits.max_frame_bytes
            {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "cross-process effect payload length does not match its admitted command",
                ));
            }
            let expected_ref = frame_ref(request_ref, payload);
            if payload_ref != &expected_ref {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "cross-process effect payload ref does not match its request-bound bytes",
                ));
            }
            debug_assert_eq!(observed_bytes, *payload_bytes);
            debug_assert_eq!(payload_ref, &expected_ref);
            Ok(Some(payload.to_vec()))
        }
        (TransportCommand::SendFrame { .. }, None) => Err(molten_node_host::error::Failure::invalid_harness(
            "cross-process send effect requires explicitly registered payload bytes",
        )),
        (_, Some(_)) => Err(molten_node_host::error::Failure::invalid_harness(
            "cross-process non-send effect must not register payload bytes",
        )),
        (_, None) => Ok(None),
    }
}

pub(super) struct ExchangeInput<'a> {
    pub(super) profile: &'a Profile,
    pub(super) protocol: &'a ProtocolDescriptor,
    pub(super) client: &'a IrohClientConfig,
    pub(super) session_id: &'a ScopedTransportId,
    pub(super) request_ref: &'a str,
    pub(super) payload: &'a [u8],
}
