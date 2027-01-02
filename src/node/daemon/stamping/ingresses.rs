//! Ingress envelope and ingress receipt values.

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct IngressReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) phase: &'a str,
    pub(in super::super) transport: &'a str,
    pub(in super::super) envelope: &'a super::super::vocabulary::transits::ControlIngressEnvelope,
    pub(in super::super) idempotency_receipt_ref: Option<&'a str>,
    pub(in super::super) queue_receipt_ref: Option<&'a str>,
    pub(in super::super) diagnostics: &'a [String],
}

pub(in super::super) struct TransportBinding<'a> {
    pub(in super::super) transport: &'a str,
    pub(in super::super) transport_check: &'a str,
}

pub(in super::super) fn ingress_envelope_value(
    input: &super::super::vocabulary::requests::ControlIngressEnvelopeInput<'_>,
    request: &crate::kernel::ControlRequest,
    operation_ref: &str,
    binding: TransportBinding<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("node-control-ingress-envelope-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_INGRESS_ENVELOPE_SCHEMA),
        crate::codec::record("transport", vec![crate::codec::string(binding.transport)]),
        crate::codec::record("topic", vec![crate::codec::string(input.topic)]),
        crate::codec::record("from-peer", vec![crate::codec::string(input.from_peer)]),
        crate::codec::record("to-node", vec![crate::codec::string(input.to_node)]),
        crate::codec::record("sequence", vec![crate::codec::string(input.sequence.to_string())]),
        crate::codec::record("operation", vec![crate::codec::string(operation_ref)]),
        crate::codec::record("request-ref", vec![crate::codec::string(&request.request_ref)]),
        crate::codec::record("request", vec![request.value.clone()]),
        crate::codec::record("peer-bootstrap", vec![crate::codec::sequence(
            input.peer_bootstrap_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("authority", vec![crate::codec::sequence(
            input.authority_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("policy", vec![crate::codec::sequence(
            input.policy_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("resource", vec![crate::codec::sequence(
            input.resource_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("evidence", vec![crate::codec::sequence(
            input.evidence_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("canonical-request-ref"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("operation-id-bound"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string(binding.transport_check),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("transport-is-not-authority"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub(in super::super) fn ingress_receipt_value(
    input: &IngressReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    debug_assert!(!input.phase.is_empty());
    debug_assert!(!input.envelope.envelope_ref.is_empty());
    Ok(crate::codec::record("node-control-ingress-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_INGRESS_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("phase", vec![crate::codec::string(input.phase)]),
        crate::codec::record("transport", vec![crate::codec::string(input.transport)]),
        crate::codec::record("topic", vec![crate::codec::string(&input.envelope.topic)]),
        crate::codec::record("from-peer", vec![crate::codec::string(&input.envelope.from_peer)]),
        crate::codec::record("to-node", vec![crate::codec::string(&input.envelope.to_node)]),
        crate::codec::record("sequence", vec![crate::codec::string(input.envelope.sequence.to_string())]),
        crate::codec::record("envelope", vec![crate::codec::string(&input.envelope.envelope_ref)]),
        crate::codec::record("operation", vec![crate::codec::string(&input.envelope.operation_ref)]),
        crate::codec::record("request", vec![crate::codec::string(&input.envelope.request.request_ref)]),
        crate::codec::record("idempotency", vec![super::super::records::fields::optional_string(
            input.idempotency_receipt_ref,
        )]),
        crate::codec::record("queue", vec![super::super::records::fields::optional_string(input.queue_receipt_ref)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![ingress_check_sequence(input)]),
    ]))
}

fn ingress_check_sequence(input: &IngressReceiptValueInput<'_>) -> preserves::IOValue {
    let has_peer_bootstrap = !input.envelope.peer_bootstrap_refs.is_empty();
    let has_authority = !input.envelope.authority_refs.is_empty() && !input.envelope.request.authority_refs.is_empty();
    let has_policy = !input.envelope.policy_refs.is_empty() && !input.envelope.request.policy_refs.is_empty();
    let has_resource = !input.envelope.resource_refs.is_empty() && !input.envelope.request.resource_refs.is_empty();
    debug_assert!(!input.envelope.envelope_ref.is_empty());
    debug_assert!(!input.decision.is_empty());
    crate::codec::sequence(vec![
        super::super::stamping::stamps::receipt_check_value(
            "peer-bootstrap-bound",
            super::super::stamping::stamps::pass_if(has_peer_bootstrap),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "authority-before-enqueue",
            super::super::stamping::stamps::pass_if(has_authority),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "authority-delegation-before-enqueue",
            super::super::stamping::stamps::pass_if(
                input.envelope.transport != super::super::vocabulary::settings::LIVE_CONTROL_INGRESS_TRANSPORT
                    || input.decision == "pass",
            ),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "policy-before-enqueue",
            super::super::stamping::stamps::pass_if(has_policy),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "resource-before-enqueue",
            super::super::stamping::stamps::pass_if(has_resource),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "delivery-idempotency-before-enqueue",
            super::super::stamping::stamps::pass_if(
                input.phase == "publish" || input.idempotency_receipt_ref.is_some() || input.decision == "deny",
            ),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "durable-inbox-boundary",
            super::super::stamping::stamps::CheckOutcome::Pass,
        ),
    ])
}

pub fn control_ingress_envelope(
    input: &super::super::vocabulary::requests::ControlIngressEnvelopeInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlIngressEnvelope> {
    control_ingress_envelope_for_transport(input, TransportBinding {
        transport: super::super::vocabulary::settings::LOCAL_CONTROL_INGRESS_TRANSPORT,
        transport_check: "iroh-local-ingress",
    })
}

pub fn control_live_ingress_envelope(
    input: &super::super::vocabulary::requests::ControlIngressEnvelopeInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlIngressEnvelope> {
    control_ingress_envelope_for_transport(input, TransportBinding {
        transport: super::super::vocabulary::settings::LIVE_CONTROL_INGRESS_TRANSPORT,
        transport_check: "live-iroh-gossip",
    })
}

fn control_ingress_envelope_for_transport(
    input: &super::super::vocabulary::requests::ControlIngressEnvelopeInput<'_>,
    binding: TransportBinding<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlIngressEnvelope> {
    let request = crate::kernel::parse_control_request(input.request_value)?;
    super::super::store::storage::validate_node_id(input.from_peer)?;
    super::super::store::storage::validate_node_id(input.to_node)?;
    super::super::store::storage::validate_node_id(input.topic)?;
    super::super::store::storage::validate_node_id(binding.transport)?;
    super::super::records::guards::validate_ingress_refs(
        input.peer_bootstrap_refs,
        "node control ingress peer bootstrap ref",
    )?;
    super::super::records::guards::validate_ingress_refs(input.authority_refs, "node control ingress authority ref")?;
    super::super::records::guards::validate_ingress_refs(input.policy_refs, "node control ingress policy ref")?;
    super::super::records::guards::validate_ingress_refs(input.resource_refs, "node control ingress resource ref")?;
    super::super::records::guards::validate_ingress_refs(input.evidence_refs, "node control ingress evidence ref")?;
    let scope_ref = crate::dedupe::remote_topic_scope_ref(crate::dedupe::RemoteTopicScope {
        topic: input.topic,
        consumer_peer: input.to_node,
    })?;
    let operation = crate::dedupe::derive_operation_id(crate::dedupe::OperationIdInput {
        scope_ref,
        producer: input.from_peer.to_string(),
        consumer: input.to_node.to_string(),
        sequence: input.sequence,
        intent: "node-control-ingress".to_string(),
        payload_ref: request.request_ref.clone(),
        policy_refs: input.policy_refs.to_vec(),
    })?;
    let value =
        super::super::stamping::ingresses::ingress_envelope_value(input, &request, &operation.operation_ref, binding)?;
    debug_assert!(!operation.operation_ref.is_empty());
    debug_assert!(!request.request_ref.is_empty());
    super::super::checks::delivery::parse_control_ingress_envelope(&value)
}
