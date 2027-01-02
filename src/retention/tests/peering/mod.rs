//! Remote GC clearance request, response, import and live transport workflows.

mod echo;
mod exchange;
mod mesh;
mod pairing;
mod staged;
mod transit;

use super::support::*;

struct FakeTransportSpec<'a> {
    operation: &'a str,
    node_id: &'a str,
    envelope_label: &'a str,
    ingress_ref: &'a str,
}

struct FakeSendSpec<'a> {
    from_peer: &'a str,
    to_node: &'a str,
    envelope_label: &'a str,
    transport_ref: &'a str,
    ticket_label: &'a str,
}

fn fake_live_transport_receipt(spec: FakeTransportSpec<'_>) -> preserves::IOValue {
    crate::codec::record("node-control-live-transport-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_TRANSPORT_RECEIPT_SCHEMA),
        crate::codec::record("operation", vec![crate::codec::string(spec.operation)]),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("transport", vec![crate::codec::string("iroh-gossip")]),
        crate::codec::record("topic", vec![crate::codec::string(crate::daemon_core::DEFAULT_CONTROL_INGRESS_TOPIC)]),
        crate::codec::record("node", vec![crate::codec::string(spec.node_id)]),
        crate::codec::record("delivered-from", vec![optional_ref_record(Some(&fake_ref(&format!(
            "{}-peer",
            spec.envelope_label
        ))))]),
        crate::codec::record("envelope", vec![crate::codec::string(fake_ref(spec.envelope_label))]),
        crate::codec::record("ingress-receipt", vec![optional_ref_record(Some(spec.ingress_ref))]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(Vec::new())]),
        checks_record(&[
            ("canonical-envelope-ref", "pass"),
            ("live-iroh-gossip", "pass"),
            ("peer-bootstrap-before-enqueue", "pass"),
            ("transport-is-not-authority", "pass"),
            ("durable-inbox-boundary", "pass"),
        ]),
    ])
}

fn fake_live_send_receipt(spec: FakeSendSpec<'_>) -> preserves::IOValue {
    crate::codec::record("node-control-live-send-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_SEND_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("transport", vec![crate::codec::string("iroh-gossip")]),
        crate::codec::record("topic", vec![crate::codec::string(crate::daemon_core::DEFAULT_CONTROL_INGRESS_TOPIC)]),
        crate::codec::record("from-peer", vec![crate::codec::string(spec.from_peer)]),
        crate::codec::record("to-node", vec![crate::codec::string(spec.to_node)]),
        crate::codec::record("receiver-ticket", vec![crate::codec::string(fake_ref(spec.ticket_label))]),
        crate::codec::record("receiver-endpoint", vec![crate::codec::string(spec.to_node)]),
        crate::codec::record("receiver-addresses", vec![crate::codec::sequence(vec![crate::codec::string(fake_ref(
            &format!("{}-address", spec.ticket_label),
        ))])]),
        crate::codec::record("envelope", vec![crate::codec::string(fake_ref(spec.envelope_label))]),
        crate::codec::record("transport-receipt", vec![optional_ref_record(Some(spec.transport_ref))]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(Vec::new())]),
        checks_record(&[
            ("receiver-ticket-bound", "pass"),
            ("receiver-address-bound", "pass"),
            ("receiver-address-supported", "pass"),
            ("receiver-ticket-expected", "pass"),
            ("operation-id-bound", "pass"),
            ("sender-state-root-evidence", "pass"),
            ("join-or-publish-succeeded", "pass"),
            ("canonical-envelope-ref", "pass"),
            ("live-iroh-gossip", "pass"),
            ("transport-is-not-authority", "pass"),
            ("durable-inbox-boundary", "pass"),
        ]),
    ])
}

struct LiveControlInput<'a> {
    target_ref: &'a str,
    payload_ref: Option<&'a str>,
    evidence_refs: &'a [String],
}

/// The shell's `gate` control request for a live clearance leg, with its canonical ref.
fn live_control_value(input: &LiveControlInput<'_>) -> crate::failures::Result<(String, preserves::IOValue)> {
    let value = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation: "gate",
        target_ref: Some(input.target_ref),
        payload_ref: input.payload_ref,
        authority_refs: &[],
        policy_refs: &[],
        resource_refs: &[],
        evidence_refs: input.evidence_refs,
    })?;
    let reference = crate::codec::canonical_hash(&value)?;
    Ok((reference, value))
}

fn fake_live_refs(label: &str) -> Vec<String> {
    (0..8).map(|index| fake_ref(&format!("{label}-live-ref-{index}"))).collect()
}
