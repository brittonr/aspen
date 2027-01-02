//! Receipt values for live sends, retries, and duplicates.

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveSendReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) from_peer: &'a str,
    pub(in super::super) ticket: &'a super::super::access::entitlements::ControlLiveTicket,
    pub(in super::super) envelope: &'a super::super::vocabulary::transits::ControlIngressEnvelope,
    pub(in super::super) transport_receipt_ref: Option<&'a str>,
    pub(in super::super) topology_profile_ref: Option<&'a str>,
    pub(in super::super) transport_profile_ref: Option<&'a str>,
    pub(in super::super) effective_max_attempts: u64,
    pub(in super::super) effective_join_timeout_ms: u64,
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveSendRetryReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) attempt: u64,
    pub(in super::super) max_attempts: u64,
    pub(in super::super) from_peer: &'a str,
    pub(in super::super) ticket: &'a super::super::access::entitlements::ControlLiveTicket,
    pub(in super::super) envelope: &'a super::super::vocabulary::transits::ControlIngressEnvelope,
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveSendDuplicateReceiptValueInput<'a> {
    pub(in super::super) from_peer: &'a str,
    pub(in super::super) ticket: &'a super::super::access::entitlements::ControlLiveTicket,
    pub(in super::super) envelope: &'a super::super::vocabulary::transits::ControlIngressEnvelope,
    pub(in super::super) prior_send_receipt_ref: &'a str,
    pub(in super::super) diagnostics: &'a [String],
}

struct LiveSendReceiptChecks {
    has_addresses: bool,
    has_supported_addresses: bool,
    has_expected_ticket_binding: bool,
    has_operation_mismatch: bool,
    has_state_root_evidence: bool,
    has_transport_success: bool,
}

fn live_send_receipt_checks(input: &LiveSendReceiptValueInput<'_>) -> LiveSendReceiptChecks {
    let has_addresses = !input.ticket.address_refs.is_empty();
    debug_assert!(!input.ticket.ticket_ref.is_empty());
    debug_assert!(!input.from_peer.is_empty());
    LiveSendReceiptChecks {
        has_addresses,
        has_operation_mismatch: super::super::records::fields::diagnostics_include(input.diagnostics, "operation-id"),
        has_supported_addresses: has_addresses
            && !super::super::records::fields::diagnostics_include(input.diagnostics, "unsupported transport address")
            && !super::super::records::fields::diagnostics_include(
                input.diagnostics,
                "address unsupported or malformed",
            )
            && !super::super::records::fields::diagnostics_include(input.diagnostics, "address parse failed")
            && !super::super::records::fields::diagnostics_include(input.diagnostics, "endpoint parse failed"),
        has_expected_ticket_binding: !super::super::records::fields::diagnostics_include(
            input.diagnostics,
            "ticket node",
        ) && !super::super::records::fields::diagnostics_include(
            input.diagnostics,
            "ticket topic",
        ) && !super::super::records::fields::diagnostics_include(
            input.diagnostics,
            "ticket endpoint",
        ),
        has_state_root_evidence: !super::super::records::fields::diagnostics_include(
            input.diagnostics,
            "sender state root",
        ) && !super::super::records::fields::diagnostics_include(
            input.diagnostics,
            "peer admission refs missing",
        ) && !super::super::records::fields::diagnostics_include(
            input.diagnostics,
            "authority grant refs missing",
        ),
        has_transport_success: input.transport_receipt_ref.is_some(),
    }
}

fn live_send_check_sequence(checks: &LiveSendReceiptChecks) -> preserves::IOValue {
    crate::codec::sequence(vec![
        super::super::stamping::stamps::receipt_check_value(
            "receiver-ticket-bound",
            super::super::stamping::stamps::CheckOutcome::Pass,
        ),
        super::super::stamping::stamps::receipt_check_value(
            "receiver-address-bound",
            super::super::stamping::stamps::pass_if(checks.has_addresses),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "receiver-address-supported",
            super::super::stamping::stamps::pass_if(checks.has_supported_addresses),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "receiver-ticket-expected",
            super::super::stamping::stamps::pass_if(checks.has_expected_ticket_binding),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "operation-id-bound",
            super::super::stamping::stamps::fail_if(checks.has_operation_mismatch),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "sender-state-root-evidence",
            super::super::stamping::stamps::pass_if(checks.has_state_root_evidence),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "join-or-publish-succeeded",
            super::super::stamping::stamps::pass_if(checks.has_transport_success),
        ),
        super::super::stamping::stamps::receipt_check_value(
            "canonical-envelope-ref",
            super::super::stamping::stamps::CheckOutcome::Pass,
        ),
        super::super::stamping::stamps::receipt_check_value(
            "live-iroh-gossip",
            super::super::stamping::stamps::CheckOutcome::Pass,
        ),
        super::super::stamping::stamps::receipt_check_value(
            "live-profile-is-not-authority",
            super::super::stamping::stamps::CheckOutcome::Pass,
        ),
        super::super::stamping::stamps::receipt_check_value(
            "transport-is-not-authority",
            super::super::stamping::stamps::CheckOutcome::Pass,
        ),
        super::super::stamping::stamps::receipt_check_value(
            "durable-inbox-boundary",
            super::super::stamping::stamps::CheckOutcome::Pass,
        ),
    ])
}

pub(in super::super) fn live_send_receipt_value(
    input: &LiveSendReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    let checks = live_send_receipt_checks(input);
    debug_assert!(!input.envelope.envelope_ref.is_empty());
    debug_assert!(!input.ticket.node_id.is_empty());
    Ok(crate::codec::record("node-control-live-send-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_SEND_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("transport", vec![crate::codec::string(
            super::super::vocabulary::settings::LIVE_CONTROL_INGRESS_TRANSPORT,
        )]),
        crate::codec::record("topic", vec![crate::codec::string(&input.envelope.topic)]),
        crate::codec::record("from-peer", vec![crate::codec::string(input.from_peer)]),
        crate::codec::record("to-node", vec![crate::codec::string(&input.ticket.node_id)]),
        crate::codec::record("receiver-ticket", vec![crate::codec::string(&input.ticket.ticket_ref)]),
        crate::codec::record("receiver-endpoint", vec![crate::codec::string(&input.ticket.live_endpoint_id)]),
        crate::codec::record("receiver-addresses", vec![crate::codec::sequence(
            input.ticket.address_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("envelope", vec![crate::codec::string(&input.envelope.envelope_ref)]),
        crate::codec::record("transport-receipt", vec![super::super::records::fields::optional_string(
            input.transport_receipt_ref,
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![live_send_check_sequence(&checks)]),
        super::super::checks::tuning::live_profile_ref_records(input.topology_profile_ref, input.transport_profile_ref),
        super::super::checks::tuning::live_effective_transport_record(
            super::super::checks::tuning::EffectiveTransportTiming {
                max_attempts: input.effective_max_attempts,
                join_timeout_ms: input.effective_join_timeout_ms,
            },
        ),
    ]))
}

pub(in super::super) fn live_send_retry_receipt_value(
    input: &LiveSendRetryReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    debug_assert!(!input.envelope.envelope_ref.is_empty());
    debug_assert!(input.attempt <= input.max_attempts || input.max_attempts == 0);
    Ok(crate::codec::record("node-control-live-send-retry-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_SEND_RETRY_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("attempt", vec![crate::codec::string(input.attempt.to_string())]),
        crate::codec::record("max-attempts", vec![crate::codec::string(input.max_attempts.to_string())]),
        crate::codec::record("transport", vec![crate::codec::string(
            super::super::vocabulary::settings::LIVE_CONTROL_INGRESS_TRANSPORT,
        )]),
        crate::codec::record("topic", vec![crate::codec::string(&input.envelope.topic)]),
        crate::codec::record("from-peer", vec![crate::codec::string(input.from_peer)]),
        crate::codec::record("to-node", vec![crate::codec::string(&input.ticket.node_id)]),
        crate::codec::record("receiver-ticket", vec![crate::codec::string(&input.ticket.ticket_ref)]),
        crate::codec::record("receiver-endpoint", vec![crate::codec::string(&input.ticket.live_endpoint_id)]),
        crate::codec::record("envelope", vec![crate::codec::string(&input.envelope.envelope_ref)]),
        crate::codec::record("operation", vec![crate::codec::string(&input.envelope.operation_ref)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![crate::codec::string("bounded-retry"), crate::codec::string("pass")]),
            crate::codec::record("check", vec![
                crate::codec::string("operation-id-bound"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("transport-is-not-authority"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub(in super::super) fn live_send_duplicate_receipt_value(
    input: &LiveSendDuplicateReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("node-control-live-send-duplicate-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_SEND_DUPLICATE_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("transport", vec![crate::codec::string(
            super::super::vocabulary::settings::LIVE_CONTROL_INGRESS_TRANSPORT,
        )]),
        crate::codec::record("topic", vec![crate::codec::string(&input.envelope.topic)]),
        crate::codec::record("from-peer", vec![crate::codec::string(input.from_peer)]),
        crate::codec::record("to-node", vec![crate::codec::string(&input.ticket.node_id)]),
        crate::codec::record("receiver-ticket", vec![crate::codec::string(&input.ticket.ticket_ref)]),
        crate::codec::record("receiver-endpoint", vec![crate::codec::string(&input.ticket.live_endpoint_id)]),
        crate::codec::record("envelope", vec![crate::codec::string(&input.envelope.envelope_ref)]),
        crate::codec::record("operation", vec![crate::codec::string(&input.envelope.operation_ref)]),
        crate::codec::record("prior-send-receipt", vec![crate::codec::string(input.prior_send_receipt_ref)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("duplicate-side-effect-suppressed"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("operation-id-bound"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("prior-send-receipt-bound"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("transport-is-not-authority"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}
