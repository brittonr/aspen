//! Node control-plane evidence for the live workflow: control requests, send and transport
//! receipts, and the diagnostics that bind them to the retention request and response.

const DIAGNOSTICS: &str = "retention live transport diagnostics";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NodeLiveTransportReceipt {
    pub(super) receipt_ref: String,
    pub(super) operation: String,
    pub(super) decision: String,
    pub(super) node_id: String,
    pub(super) envelope_ref: String,
    pub(super) ingress_receipt_ref: Option<String>,
    pub(super) diagnostics: Vec<String>,
}

const RECEIPT_LABEL: &str = "node-control-live-transport-receipt-v1";
const RECEIPT_ARITY: u64 = 13;
const LEGACY_RECEIPT_ARITY: u64 = 11;

pub(super) fn parse_receipt(value: &preserves::IOValue) -> crate::error::Result<NodeLiveTransportReceipt> {
    let packed = crate::preserves_rail::packed_from_iovalue(value)?;
    let fields = packed
        .symbol_record_fields(RECEIPT_LABEL, RECEIPT_ARITY)
        .or_else(|| packed.symbol_record_fields(RECEIPT_LABEL, LEGACY_RECEIPT_ARITY))
        .ok_or_else(|| crate::error::Failure::invalid_harness(format!("expected <{RECEIPT_LABEL} ...>")))?;
    receipt_fields(&packed, fields)
}

fn receipt_fields(
    packed: &molten_preserves_core::model::PackedValue,
    fields: &[molten_preserves_core::model::PackedValue],
) -> crate::error::Result<NodeLiveTransportReceipt> {
    let field = |index: usize| {
        fields
            .get(index)
            .ok_or_else(|| crate::error::Failure::invalid_harness(format!("expected <{RECEIPT_LABEL} ...>")))
    };
    let schema = molten_preserves_core::schema::NODE_CONTROL_LIVE_TRANSPORT_RECEIPT_SCHEMA;
    molten_retention_core::codec::reader::require_schema(field(0)?, schema, "node control live transport receipt")?;
    let checks = molten_retention_core::codec::reader::parse_checks(field(10)?)?;
    molten_retention_core::codec::reader::require_check(
        &checks,
        "transport-is-not-authority",
        "node control live transport",
    )?;
    let decision = molten_retention_core::codec::reader::record_string(field(2)?, "decision")?;
    molten_retention_core::vocab::validate_decision(&decision)?;
    Ok(NodeLiveTransportReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(packed),
        operation: molten_retention_core::codec::reader::record_string(field(1)?, "operation")?,
        decision,
        node_id: molten_retention_core::codec::reader::record_string(field(5)?, "node")?,
        envelope_ref: molten_retention_core::codec::reader::record_ref(field(7)?, "envelope")?,
        ingress_receipt_ref: molten_retention_core::codec::reader::record_optional_ref(field(8)?, "ingress-receipt")?,
        diagnostics: molten_retention_core::codec::reader::record_string_sequence(field(9)?, "diagnostics")?,
    })
}

pub(super) fn publish_ref(send: &crate::node_daemon::ControlLiveSendReceipt) -> String {
    send.transport_receipt_ref.clone().unwrap_or_else(|| send.receipt_ref.clone())
}

pub(super) fn control_diagnostics(
    phase: &str,
    control: &crate::node_runtime::ControlRequest,
    expected_target_ref: &str,
    expected_payload_ref: Option<&str>,
) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if control.operation != "gate" {
        diagnostics.push(format!("remote-clearance-live-{phase}-wrong-operation:{}", control.operation));
    }
    if control.target_ref.as_deref() != Some(expected_target_ref) {
        diagnostics.push(format!("remote-clearance-live-{phase}-wrong-target"));
    }
    if control.payload_ref.as_deref() != expected_payload_ref {
        diagnostics.push(format!("remote-clearance-live-{phase}-wrong-payload"));
    }
    diagnostics
}

pub(super) fn send_diagnostics(phase: &str, send: &crate::node_daemon::ControlLiveSendReceipt) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(send.diagnostics.len().saturating_add(2));
    for diagnostic in &send.diagnostics {
        diagnostics.push(format!("remote-clearance-live-{phase}:{diagnostic}"));
    }
    if send.decision != "pass" {
        diagnostics.push(format!("remote-clearance-live-{phase}-send-deny:{}", send.decision));
    }
    if send.transport_receipt_ref.is_none() {
        diagnostics.push(format!("remote-clearance-live-{phase}-missing-transport-receipt"));
    }
    diagnostics
}

pub(super) fn transport_diagnostics(phase: &str, value: &preserves::IOValue) -> crate::error::Result<Vec<String>> {
    received_diagnostics(phase, &parse_receipt(value)?)
}

pub(super) fn received_diagnostics(
    phase: &str,
    receipt: &NodeLiveTransportReceipt,
) -> crate::error::Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    for diagnostic in &receipt.diagnostics {
        molten_retention_core::guard::push_note(
            &mut diagnostics,
            format!("remote-clearance-live-{phase}:{diagnostic}"),
            DIAGNOSTICS,
        )?;
    }
    if receipt.decision != "pass" {
        let note = format!("remote-clearance-live-{phase}-transport-deny:{}:{}", receipt.operation, receipt.decision);
        molten_retention_core::guard::push_note(&mut diagnostics, note, DIAGNOSTICS)?;
    }
    Ok(diagnostics)
}

pub(super) fn receive_binding_diagnostics(
    phase: &str,
    send: &crate::node_daemon::ControlLiveSendReceipt,
    receive: &NodeLiveTransportReceipt,
    expected_ingress_ref: &str,
) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if receive.operation != "receive" {
        diagnostics.push(format!("remote-clearance-live-{phase}-not-receive:{}", receive.operation));
    }
    if receive.envelope_ref != send.envelope_ref {
        diagnostics.push(format!("remote-clearance-live-{phase}-wrong-envelope"));
    }
    if receive.node_id != send.to_node {
        diagnostics.push(format!("remote-clearance-live-{phase}-wrong-node"));
    }
    if receive.ingress_receipt_ref.as_deref() != Some(expected_ingress_ref) {
        diagnostics.push(format!("remote-clearance-live-{phase}-wrong-ingress"));
    }
    diagnostics
}

/// The scoped control-plane `gate` request that carries a retention request or response.
pub(super) struct ControlRequestInput<'a> {
    pub(super) target_ref: &'a str,
    pub(super) payload_ref: Option<&'a str>,
    pub(super) authority_refs: &'a [String],
    pub(super) policy_refs: &'a [String],
    pub(super) resource_refs: &'a [String],
    pub(super) evidence_refs: &'a [String],
}

pub(super) fn control_request_value(
    input: &ControlRequestInput<'_>,
) -> crate::error::Result<(String, preserves::IOValue)> {
    let value = crate::node_runtime::control_request_value(&crate::node_runtime::ControlRequestValueInput {
        operation: "gate",
        target_ref: Some(input.target_ref),
        payload_ref: input.payload_ref,
        authority_refs: input.authority_refs,
        policy_refs: input.policy_refs,
        resource_refs: input.resource_refs,
        evidence_refs: input.evidence_refs,
    })?;
    let reference = crate::preserves_rail::canonical_hash(&value)?;
    Ok((reference, value))
}
