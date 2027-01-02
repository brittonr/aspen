use super::super::*;

pub(in super::super) const LIVE_TRANSPORT_LABEL: &str = "node-control-live-transport-receipt-v1";
pub(in super::super) const LIVE_TRANSPORT_ARITIES: [usize; 2] = [11, 13];
pub(in super::super) const LIVE_TRANSPORT_OPERATION_INDEX: usize = 1;
pub(in super::super) const LIVE_TRANSPORT_DECISION_INDEX: usize = 2;
pub(in super::super) const LIVE_TRANSPORT_NODE_INDEX: usize = 5;
pub(in super::super) const LIVE_TRANSPORT_ENVELOPE_INDEX: usize = 7;
/// One sender's live send receipt plus the receiver's live receive receipt.
pub(in super::super) const CROSS_NODE_TRANSPORT_RECEIPTS: usize = 2;
/// Leading fields searched for a `<decision "...">` record on an otherwise unclassified child.
pub(in super::super) const CHILD_DECISION_SEARCH_FIELDS: usize = 3;

pub(in super::super) struct LiveReceive {
    pub(in super::super) receipt_ref: String,
    pub(in super::super) decision: String,
    pub(in super::super) node_id: String,
    pub(in super::super) envelope_ref: String,
}

// r[impl molten.evidence_gates.vm_shard_derived_decision_only]
// r[impl molten.evidence_gates.flake_checks_canonical_non_circular]
/// Verifies a live send from one observed node and its receive on another observed node.
///
/// A multi-node shard without that pair is denied: loopback ingress, a dry-run apply or a send that
/// another node never received is not cross-node transport. Returns `[send ref, receive ref]`.
pub(in super::super) fn cross_node_transport(
    observations: &[NodeObservation],
    values: &[IoValue],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<Vec<String>> {
    if values.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness("VM shard transport receipt count exceeds bound"));
    }
    if observations.len() < 2 && values.is_empty() {
        return Ok(Vec::new());
    }
    let mut sends = Vec::with_capacity(values.len());
    let mut receives = Vec::with_capacity(values.len());
    for value in values {
        if let Ok(send) = crate::daemon_core::parse_control_live_send_receipt(value) {
            sends.push(send);
        } else if let Some(receive) = parse_live_receive(value)? {
            receives.push(receive);
        } else {
            let reference = crate::codec::canonical_hash(value)?;
            push_diagnostic(diagnostics, format!("vm-shard-transport-receipt-not-canonical:{reference}"))?;
        }
    }
    let ([send], [receive]) = (sends.as_slice(), receives.as_slice()) else {
        push_diagnostic(diagnostics, "vm-shard-cross-node-transport-unobserved".to_string())?;
        return Ok(Vec::new());
    };
    let node_ids = observations.iter().map(|observation| observation.node_id.as_str()).collect::<OrderedSet<_>>();
    for (is_denied, diagnostic) in [
        (send.decision != "pass", "vm-shard-transport-send-not-pass".to_string()),
        (receive.decision != "pass", "vm-shard-transport-receive-not-pass".to_string()),
        (receive.envelope_ref != send.envelope_ref, "vm-shard-transport-envelope-mismatch".to_string()),
        (receive.node_id != send.to_node, "vm-shard-transport-receiver-mismatch".to_string()),
        (send.from_peer == send.to_node, format!("vm-shard-transport-loopback:{}", send.to_node)),
        (
            !node_ids.contains(send.from_peer.as_str()),
            format!("vm-shard-transport-sender-unobserved:{}", send.from_peer),
        ),
        (
            !node_ids.contains(send.to_node.as_str()),
            format!("vm-shard-transport-receiver-unobserved:{}", send.to_node),
        ),
    ] {
        if is_denied {
            push_diagnostic(diagnostics, diagnostic)?;
        }
    }
    debug_assert_eq!(sends.len(), 1);
    debug_assert_eq!(receives.len(), 1);
    Ok(vec![send.receipt_ref.clone(), receive.receipt_ref.clone()])
}

/// A canonical live transport receipt whose operation is `receive`; `None` for anything else.
pub(in super::super) fn parse_live_receive(value: &IoValue) -> Result<Option<LiveReceive>> {
    let Some(fields) = value.collect_simple_record(LIVE_TRANSPORT_LABEL, None) else {
        return Ok(None);
    };
    if !LIVE_TRANSPORT_ARITIES.contains(&fields.fields_iter().count()) {
        return Ok(None);
    }
    let schema = required_string(&fields[0], "live transport schema").ok();
    let operation =
        required_record_string(&fields[LIVE_TRANSPORT_OPERATION_INDEX], "operation", FieldCtx("live operation")).ok();
    let is_receive = schema.as_deref() == Some(crate::codec::NODE_CONTROL_LIVE_TRANSPORT_RECEIPT_SCHEMA)
        && operation.as_deref() == Some("receive");
    if !is_receive {
        return Ok(None);
    }
    let decision =
        required_record_string(&fields[LIVE_TRANSPORT_DECISION_INDEX], "decision", FieldCtx("live decision")).ok();
    let node_id = required_record_string(&fields[LIVE_TRANSPORT_NODE_INDEX], "node", FieldCtx("live receiver")).ok();
    let envelope_ref =
        required_record_ref(&fields[LIVE_TRANSPORT_ENVELOPE_INDEX], "envelope", FieldCtx("live envelope")).ok();
    let (Some(decision), Some(node_id), Some(envelope_ref)) = (decision, node_id, envelope_ref) else {
        return Ok(None);
    };
    debug_assert!(is_receive);
    debug_assert!(!envelope_ref.is_empty());
    Ok(Some(LiveReceive {
        receipt_ref: crate::codec::canonical_hash(value)?,
        decision,
        node_id,
        envelope_ref,
    }))
}

// r[impl molten.evidence_gates.vm_shard_derived_decision_only]
/// Every child workflow the test run names must be supplied with a decodable passing decision.
pub(in super::super) fn shard_child_diagnostics(
    test_run_child_refs: &[String],
    child_values: &[IoValue],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<Vec<String>> {
    let children = parse_child_receipts(child_values)?;
    let supplied = children
        .iter()
        .zip(child_values)
        .map(|(child, value)| (child.child_ref.as_str(), (child, value)))
        .collect::<OrderedMap<_, _>>();
    for child_ref in test_run_child_refs {
        let Some((child, value)) = supplied.get(child_ref.as_str()) else {
            push_diagnostic(diagnostics, format!("vm-shard-child-receipt-unobserved:{child_ref}"))?;
            continue;
        };
        match child_decision(child, value) {
            None => push_diagnostic(diagnostics, format!("vm-shard-child-decision-undecodable:{child_ref}"))?,
            Some(decision) if decision != "pass" => {
                push_diagnostic(diagnostics, format!("vm-shard-child-receipt-not-pass:{child_ref}:{decision}"))?;
            }
            Some(_) => {}
        }
    }
    debug_assert_eq!(children.len(), child_values.len());
    debug_assert_eq!(supplied.len(), children.len());
    Ok(children.into_iter().map(|child| child.child_ref).collect())
}

/// A child's decision: the known VM receipt classes, else the first `<decision "...">` record among
/// the leading fields of a canonical receipt record.
pub(in super::super) fn child_decision(child: &ParsedChildReceipt, value: &IoValue) -> Option<String> {
    if child.decision != UNKNOWN_CHILD_DECISION {
        return Some(child.decision.clone());
    }
    if !preserves::ValueImpl::is_record(value) {
        return None;
    }
    let label_value = preserves::ValueImpl::label(value);
    let label = preserves::ValueImpl::as_symbol(&label_value)?.into_owned();
    let fields = value.collect_simple_record(&label, None)?;
    fields
        .fields_iter()
        .take(CHILD_DECISION_SEARCH_FIELDS)
        .find_map(|field| required_record_string(field, "decision", FieldCtx("child decision")).ok())
}
