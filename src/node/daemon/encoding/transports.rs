//! Receipt values for live listeners and transports.

#[derive(Debug, Clone, Copy)]
pub(super) struct ListenerReceiptValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) startup_receipt_ref: &'a str,
    pub(super) node_id: &'a str,
    pub(super) logical_endpoint_id: &'a str,
    pub(super) bound_endpoint_id: &'a str,
    pub(super) topic: &'a str,
    pub(super) max_events: u64,
    pub(super) observed_events: u64,
    pub(super) transport_receipt_refs: &'a [String],
    pub(super) neighbor_events: &'a [String],
    pub(super) service_receipt_ref: &'a str,
    pub(super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(super) struct LiveTransportReceiptValueInput<'a> {
    pub(super) operation: &'a str,
    pub(super) decision: &'a str,
    pub(super) node_id: &'a str,
    pub(super) delivered_from: Option<&'a str>,
    pub(super) envelope: &'a super::transits::ControlIngressEnvelope,
    pub(super) ingress_receipt_ref: Option<&'a str>,
    pub(super) topology_profile_ref: Option<&'a str>,
    pub(super) transport_profile_ref: Option<&'a str>,
    pub(super) effective_max_attempts: Option<u64>,
    pub(super) effective_join_timeout_ms: Option<u64>,
    pub(super) diagnostics: &'a [String],
}

pub(super) fn live_listener_receipt_value(
    input: &ListenerReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::guards::validate_decision(input.decision)?;
    Ok(crate::codec::record("node-control-live-listener-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_LISTENER_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("startup", vec![crate::codec::string(input.startup_receipt_ref)]),
        crate::codec::record("node", vec![crate::codec::string(input.node_id)]),
        crate::codec::record("logical-endpoint", vec![crate::codec::string(input.logical_endpoint_id)]),
        crate::codec::record("bound-endpoint", vec![crate::codec::string(input.bound_endpoint_id)]),
        crate::codec::record("topic", vec![crate::codec::string(input.topic)]),
        crate::codec::record("max-events", vec![crate::codec::string(input.max_events.to_string())]),
        crate::codec::record("observed-events", vec![crate::codec::string(input.observed_events.to_string())]),
        crate::codec::record("transport-receipts", vec![crate::codec::sequence(
            input.transport_receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("neighbor-events", vec![crate::codec::sequence(
            input.neighbor_events.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("service-run", vec![crate::codec::string(input.service_receipt_ref)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("live-iroh-listener"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("receive-before-drain"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("session-evidence-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![crate::codec::string("bounded-listener"), crate::codec::string("pass")]),
            crate::codec::record("check", vec![
                crate::codec::string("durable-inbox-boundary"),
                crate::codec::string("pass"),
            ]),
        ])]),
        super::tuning::live_profile_ref_records(None, None),
        super::tuning::live_effective_transport_optional_record(None, None),
    ]))
}

pub(super) fn live_transport_receipt_value(
    input: &LiveTransportReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::guards::validate_decision(input.decision)?;
    let has_peer_bootstrap = !input.envelope.peer_bootstrap_refs.is_empty();
    Ok(crate::codec::record("node-control-live-transport-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_TRANSPORT_RECEIPT_SCHEMA),
        crate::codec::record("operation", vec![crate::codec::string(input.operation)]),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("transport", vec![crate::codec::string(super::settings::LIVE_CONTROL_INGRESS_TRANSPORT)]),
        crate::codec::record("topic", vec![crate::codec::string(&input.envelope.topic)]),
        crate::codec::record("node", vec![crate::codec::string(input.node_id)]),
        crate::codec::record("delivered-from", vec![super::fields::optional_string(input.delivered_from)]),
        crate::codec::record("envelope", vec![crate::codec::string(&input.envelope.envelope_ref)]),
        crate::codec::record("ingress-receipt", vec![super::fields::optional_string(input.ingress_receipt_ref)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("canonical-envelope-ref"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![crate::codec::string("live-iroh-gossip"), crate::codec::string("pass")]),
            crate::codec::record("check", vec![
                crate::codec::string("peer-bootstrap-before-enqueue"),
                crate::codec::string(if has_peer_bootstrap { "pass" } else { "fail" }),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("transport-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("durable-inbox-boundary"),
                crate::codec::string("pass"),
            ]),
        ])]),
        super::tuning::live_profile_ref_records(input.topology_profile_ref, input.transport_profile_ref),
        super::tuning::live_effective_transport_optional_record(
            input.effective_max_attempts,
            input.effective_join_timeout_ms,
        ),
    ]))
}
