//! Shared receipt value helpers and live workflow receipt values.

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct AuthorityReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) envelope: &'a super::super::vocabulary::transits::ControlIngressEnvelope,
    pub(in super::super) grant_ref: Option<&'a str>,
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveWorkflowReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) ticket: &'a super::super::access::entitlements::ControlLiveTicket,
    pub(in super::super) admission: &'a super::super::access::entitlements::ControlLivePeerAdmission,
    pub(in super::super) authority: &'a super::super::access::entitlements::ControlAuthorityGrant,
    pub(in super::super) send: &'a super::super::vocabulary::transits::ControlLiveSendReceipt,
    pub(in super::super) receive_receipt_refs: &'a [String],
    pub(in super::super) listener_receipt_ref: Option<&'a str>,
    pub(in super::super) service_receipt_ref: &'a str,
    pub(in super::super) diagnostics: &'a [String],
}

pub(in super::super) fn receipt_value(
    input: &AuthorityReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    debug_assert!(!input.envelope.envelope_ref.is_empty());
    debug_assert!(!input.envelope.request.operation.is_empty());
    Ok(crate::codec::record("node-control-authority-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_AUTHORITY_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("envelope", vec![crate::codec::string(&input.envelope.envelope_ref)]),
        crate::codec::record("request", vec![crate::codec::string(&input.envelope.request.request_ref)]),
        crate::codec::record("from-peer", vec![crate::codec::string(&input.envelope.from_peer)]),
        crate::codec::record("to-node", vec![crate::codec::string(&input.envelope.to_node)]),
        crate::codec::record("operation", vec![crate::codec::string(&input.envelope.request.operation)]),
        crate::codec::record("grant", vec![super::super::records::fields::optional_string(input.grant_ref)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("peer-node-bound"),
                crate::codec::string(if input.grant_ref.is_some() { "pass" } else { "fail" }),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("operation-scope-bound"),
                crate::codec::string(if input.grant_ref.is_some() { "pass" } else { "fail" }),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("revocation-checked-at-ingress"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("transport-is-not-authority"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub(in super::super) fn live_workflow_receipt_value(
    input: &LiveWorkflowReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    debug_assert!(!input.ticket.ticket_ref.is_empty());
    debug_assert!(!input.service_receipt_ref.is_empty());
    Ok(crate::codec::record("node-control-live-workflow-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("topic", vec![crate::codec::string(&input.ticket.topic)]),
        crate::codec::record("peer", vec![crate::codec::string(&input.admission.peer_id)]),
        crate::codec::record("node", vec![crate::codec::string(&input.ticket.node_id)]),
        crate::codec::record("receiver-ticket", vec![crate::codec::string(&input.ticket.ticket_ref)]),
        crate::codec::record("peer-admission", vec![crate::codec::string(&input.admission.admission_ref)]),
        crate::codec::record("authority-grant", vec![crate::codec::string(&input.authority.grant_ref)]),
        crate::codec::record("send-receipt", vec![crate::codec::string(&input.send.receipt_ref)]),
        crate::codec::record("receive-receipts", vec![crate::codec::sequence(
            input.receive_receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("listener-receipt", vec![super::super::records::fields::optional_string(
            input.listener_receipt_ref,
        )]),
        crate::codec::record("service-run", vec![crate::codec::string(input.service_receipt_ref)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![live_workflow_check_sequence(input)]),
    ]))
}

fn live_workflow_check_sequence(input: &LiveWorkflowReceiptValueInput<'_>) -> preserves::IOValue {
    crate::codec::sequence(vec![
        receipt_check_value("ticket-admission-bound", pass_if(input.admission.ticket_ref == input.ticket.ticket_ref)),
        receipt_check_value(
            "authority-grant-bound",
            pass_if(
                input.authority.peer_id == input.admission.peer_id && input.authority.node_id == input.ticket.node_id,
            ),
        ),
        receipt_check_value("send-ticket-bound", pass_if(input.send.receiver_ticket_ref == input.ticket.ticket_ref)),
        receipt_check_value("receive-before-service", fail_if(input.receive_receipt_refs.is_empty())),
        receipt_check_value("transport-is-not-authority", CheckOutcome::Pass),
        receipt_check_value("durable-inbox-boundary", CheckOutcome::Pass),
    ])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum CheckOutcome {
    Pass,
    Fail,
}

impl CheckOutcome {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
        }
    }
}

pub(in super::super) fn pass_if(condition: bool) -> CheckOutcome {
    if condition {
        CheckOutcome::Pass
    } else {
        CheckOutcome::Fail
    }
}

pub(in super::super) fn fail_if(condition: bool) -> CheckOutcome {
    if condition {
        CheckOutcome::Fail
    } else {
        CheckOutcome::Pass
    }
}

pub(in super::super) fn receipt_check_value(name: &str, status: CheckOutcome) -> preserves::IOValue {
    crate::codec::record("check", vec![crate::codec::string(name), crate::codec::string(status.as_str())])
}
