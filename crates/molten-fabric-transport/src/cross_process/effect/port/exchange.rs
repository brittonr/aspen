use super::*;

pub(super) fn run_exchange(input: ExchangeInput<'_>) -> molten_node_host::error::Result<FrameEvidence> {
    let ExchangeInput {
        profile,
        protocol,
        client,
        session_id,
        request_ref,
        payload,
    } = input;
    let input = ClientInput {
        profile: profile.clone(),
        protocol: protocol.clone(),
        capability: client.capability.clone(),
        bind_addr: client.bind_addr,
        expected: client.expected.clone(),
        endpoint: client.endpoint.clone(),
        admission: client.admission,
        session_ref: session_id.opaque_ref.clone(),
        request_ref: request_ref.to_string(),
    };
    let payload = payload.to_vec();
    let timeout = client.timeout;
    debug_assert!(!input.session_ref.is_empty());
    debug_assert!(!input.request_ref.is_empty());
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!(
                "cross-process effect runtime creation failed: {error}"
            ))
        })?;
        runtime.block_on(exchange_frame(input, &payload, timeout))
    })
    .join()
    .map_err(|_| molten_node_host::error::Failure::invalid_harness("cross-process effect worker panicked"))?
}

pub(super) struct ExpectedExchange<'a> {
    pub(super) request_ref: &'a str,
    pub(super) payload_ref: &'a str,
    pub(super) payload_bytes: u64,
}

pub(super) fn matching_exchange_evidence(evidence: &FrameEvidence, expected: ExpectedExchange<'_>) -> bool {
    evidence.role == EndpointParticipantRole::Client
        && evidence.request_ref == expected.request_ref
        && evidence.payload_ref == expected.payload_ref
        && evidence.acknowledgement_ref == expected.payload_ref
        && evidence.payload_bytes == expected.payload_bytes
        && evidence.delivery == DeliveryOutcome::Delivered
        && evidence.retry == RetryDisposition::NotApplicable
        && evidence.automatic_retry_count == 0
}

pub(super) fn fail_canonical_session(
    adapter: &mut IrohAdapter,
    operation_id: &str,
    session_id: &ScopedTransportId,
    class: TransportFailureClass,
) -> std::result::Result<Transition, String> {
    adapter
        .execute_command(&TransportCommand::FailSession {
            operation_id: operation_id.to_string(),
            session_id: session_id.clone(),
            class,
            delivery_definitive: false,
        })
        .map_err(|error| error.to_string())
}

pub(super) fn output(
    effect: &molten_core::system_extension::TypedEffectRequest,
    output_ref: String,
) -> ChannelEffectOutput {
    ChannelEffectOutput {
        output_schema_ref: effect.output_schema_ref.clone(),
        output_ref,
    }
}
