//! Remote GC clearance request, response, import and live transport workflows.

mod echo;
mod exchange;
mod mesh;
mod pairing;
mod staged;
mod transit;

use super::support::*;

fn fake_live_transport_receipt(
    operation: &str,
    node_id: &str,
    envelope_label: &str,
    ingress_ref: &str,
) -> preserves::IOValue {
    crate::preserves_rail::record("node-control-live-transport-receipt-v1", vec![
        crate::preserves_rail::string(crate::preserves_rail::NODE_CONTROL_LIVE_TRANSPORT_RECEIPT_SCHEMA),
        crate::preserves_rail::record("operation", vec![crate::preserves_rail::string(operation)]),
        crate::preserves_rail::record("decision", vec![crate::preserves_rail::string("pass")]),
        crate::preserves_rail::record("transport", vec![crate::preserves_rail::string("iroh-gossip")]),
        crate::preserves_rail::record("topic", vec![crate::preserves_rail::string(
            crate::node_daemon::DEFAULT_CONTROL_INGRESS_TOPIC,
        )]),
        crate::preserves_rail::record("node", vec![crate::preserves_rail::string(node_id)]),
        crate::preserves_rail::record("delivered-from", vec![optional_ref_record(Some(&fake_ref(&format!(
            "{envelope_label}-peer"
        ))))]),
        crate::preserves_rail::record("envelope", vec![crate::preserves_rail::string(fake_ref(envelope_label))]),
        crate::preserves_rail::record("ingress-receipt", vec![optional_ref_record(Some(ingress_ref))]),
        crate::preserves_rail::record("diagnostics", vec![crate::preserves_rail::sequence(Vec::new())]),
        checks_record(&[
            ("canonical-envelope-ref", "pass"),
            ("live-iroh-gossip", "pass"),
            ("peer-bootstrap-before-enqueue", "pass"),
            ("transport-is-not-authority", "pass"),
            ("durable-inbox-boundary", "pass"),
        ]),
    ])
}

fn fake_live_send_receipt(
    from_peer: &str,
    to_node: &str,
    envelope_label: &str,
    transport_ref: &str,
    ticket_label: &str,
) -> preserves::IOValue {
    crate::preserves_rail::record("node-control-live-send-receipt-v1", vec![
        crate::preserves_rail::string(crate::preserves_rail::NODE_CONTROL_LIVE_SEND_RECEIPT_SCHEMA),
        crate::preserves_rail::record("decision", vec![crate::preserves_rail::string("pass")]),
        crate::preserves_rail::record("transport", vec![crate::preserves_rail::string("iroh-gossip")]),
        crate::preserves_rail::record("topic", vec![crate::preserves_rail::string(
            crate::node_daemon::DEFAULT_CONTROL_INGRESS_TOPIC,
        )]),
        crate::preserves_rail::record("from-peer", vec![crate::preserves_rail::string(from_peer)]),
        crate::preserves_rail::record("to-node", vec![crate::preserves_rail::string(to_node)]),
        crate::preserves_rail::record("receiver-ticket", vec![crate::preserves_rail::string(fake_ref(ticket_label))]),
        crate::preserves_rail::record("receiver-endpoint", vec![crate::preserves_rail::string(to_node)]),
        crate::preserves_rail::record("receiver-addresses", vec![crate::preserves_rail::sequence(vec![
            crate::preserves_rail::string(fake_ref(&format!("{ticket_label}-address"))),
        ])]),
        crate::preserves_rail::record("envelope", vec![crate::preserves_rail::string(fake_ref(envelope_label))]),
        crate::preserves_rail::record("transport-receipt", vec![optional_ref_record(Some(transport_ref))]),
        crate::preserves_rail::record("diagnostics", vec![crate::preserves_rail::sequence(Vec::new())]),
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
fn live_control_value(input: &LiveControlInput<'_>) -> crate::error::Result<(String, preserves::IOValue)> {
    let value = crate::node_runtime::control_request_value(&crate::node_runtime::ControlRequestValueInput {
        operation: "gate",
        target_ref: Some(input.target_ref),
        payload_ref: input.payload_ref,
        authority_refs: &[],
        policy_refs: &[],
        resource_refs: &[],
        evidence_refs: input.evidence_refs,
    })?;
    let reference = crate::preserves_rail::canonical_hash(&value)?;
    Ok((reference, value))
}

fn fake_live_refs(label: &str) -> Vec<String> {
    (0..8).map(|index| fake_ref(&format!("{label}-live-ref-{index}"))).collect()
}
