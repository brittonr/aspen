//! Live ingress receipt from gossip events and raw bytes.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveIngressTarget<'a> {
    pub topic: &'a str,
    pub receiver_node: &'a str,
}

pub fn receive_control_live_ingress_event(
    state_root: &std::path::Path,
    event: &iroh_gossip::api::Event,
    target: LiveIngressTarget<'_>,
) -> crate::failures::Result<Option<super::super::vocabulary::transits::ControlLiveIngressReceive>> {
    let state_root = crate::node_state::DirectoryRoot::open(state_root)?;
    receive_control_live_ingress_event_with_root(&state_root, event, target)
}

pub(in super::super) fn receive_control_live_ingress_event_with_root(
    state_root: &crate::node_state::DirectoryRoot,
    event: &iroh_gossip::api::Event,
    target: LiveIngressTarget<'_>,
) -> crate::failures::Result<Option<super::super::vocabulary::transits::ControlLiveIngressReceive>> {
    let iroh_gossip::api::Event::Received(message) = event else {
        return Ok(None);
    };
    let delivered_from = format!("iroh:{}", message.delivered_from);
    receive_control_live_ingress_bytes_with_root(state_root, IncomingLiveBytes {
        topic: target.topic,
        receiver_node: target.receiver_node,
        delivered_from: &delivered_from,
        bytes: message.content.as_ref(),
    })
    .map(Some)
}

/// Fail-closed event handler for long-lived listeners (`scan_events`): drops malformed,
/// unauthenticated, or spoofed packets in memory with ZERO disk writes and returns `Ok(None)` so a
/// hostile packet NEVER terminates or aborts the listener loop.
pub(in super::super) fn try_receive_admitted_live_ingress_event(
    state_root: &crate::node_state::DirectoryRoot,
    event: &iroh_gossip::api::Event,
    target: LiveIngressTarget<'_>,
) -> crate::failures::Result<Option<super::super::vocabulary::transits::ControlLiveIngressReceive>> {
    let iroh_gossip::api::Event::Received(message) = event else {
        return Ok(None);
    };
    let delivered_from = format!("iroh:{}", message.delivered_from);
    debug_assert!(delivered_from.starts_with("iroh:"));
    debug_assert!(!target.topic.is_empty());
    match receive_control_live_ingress_bytes_with_root(state_root, IncomingLiveBytes {
        topic: target.topic,
        receiver_node: target.receiver_node,
        delivered_from: &delivered_from,
        bytes: message.content.as_ref(),
    }) {
        Ok(received) => {
            let decision = super::super::ops::draining::ingress_receipt_decision(&received.ingress_receipt_value)?;
            if decision == "pass" {
                Ok(Some(received))
            } else {
                Ok(None)
            }
        }
        Err(_) => Ok(None),
    }
}

pub fn receive_control_live_ingress_bytes(
    input: &super::super::vocabulary::requests::ControlLiveIngressReceiveBytesInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveIngressReceive> {
    let state_root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    super::super::store::storage::validate_state_root(input.state_root)?;
    receive_control_live_ingress_bytes_with_root(&state_root, IncomingLiveBytes {
        topic: input.topic,
        receiver_node: input.receiver_node,
        delivered_from: input.delivered_from,
        bytes: input.bytes,
    })
}

struct IncomingLiveBytes<'a> {
    topic: &'a str,
    receiver_node: &'a str,
    delivered_from: &'a str,
    bytes: &'a [u8],
}

fn authenticate_live_ingress_bytes(
    state_root: &crate::node_state::DirectoryRoot,
    incoming: &IncomingLiveBytes<'_>,
) -> crate::failures::Result<(preserves::IOValue, super::super::vocabulary::transits::ControlIngressEnvelope)> {
    // Phase 1 (strictly in-memory / read-only, ZERO disk writes):
    // Validate QUIC transport identity (`delivered_from`), parse canonical Preserves envelope,
    // verify node target, cryptographically bind `delivered_from` to the admitted peer's pinned
    // `iroh::EndpointId`, and verify authority delegation BEFORE touching disk.
    super::super::store::storage::validate_node_id(incoming.topic)?;
    super::super::store::storage::validate_node_id(incoming.receiver_node)?;
    super::super::listen::endpoints::validate_iroh_endpoint_id(incoming.delivered_from)?;
    let value = crate::codec::parse_canonical_bytes(incoming.bytes)?;
    let envelope = super::super::checks::delivery::parse_control_ingress_envelope(&value)?;
    let mut diagnostics = super::super::online::inbound::live_receive_diagnostics(
        LiveIngressTarget {
            topic: incoming.topic,
            receiver_node: incoming.receiver_node,
        },
        incoming.delivered_from,
        &envelope,
    );
    if diagnostics.is_empty() {
        let identity = crate::credential::parse_identity(&super::super::store::storage::read_preserves(
            state_root,
            &crate::node_state::RelativePath::parse(super::super::vocabulary::settings::IDENTITY_FILE)?,
        )?)?;
        if envelope.to_node != identity.node_id {
            diagnostics.push(format!(
                "node control live receive target {} does not match local node {}",
                envelope.to_node, identity.node_id
            ));
        }
    }
    if diagnostics.is_empty() {
        diagnostics.extend(super::super::trust::newcomers::evaluate_live_peer_bootstrap(
            state_root,
            &envelope,
            Some(incoming.delivered_from),
        )?);
    }
    if diagnostics.is_empty() {
        let (_grant_ref, authority_diagnostics) = super::super::trust::mandates::check_live_authority_delegation(
            state_root,
            &envelope,
            Some(incoming.delivered_from),
        )?;
        diagnostics.extend(authority_diagnostics);
    }
    if !diagnostics.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node control live ingress rejected in memory before disk write (delivered_from={}): {}",
            incoming.delivered_from,
            diagnostics.join("; ")
        )));
    }
    debug_assert!(diagnostics.is_empty());
    debug_assert_eq!(envelope.to_node, incoming.receiver_node);
    Ok((value, envelope))
}

fn persist_and_deliver_live_ingress(
    state_root: &crate::node_state::DirectoryRoot,
    incoming: &IncomingLiveBytes<'_>,
    value: &preserves::IOValue,
    envelope: super::super::vocabulary::transits::ControlIngressEnvelope,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveIngressReceive> {
    // Phase 2 (post-authentication persistence & delivery):
    let mut diagnostics = Vec::new();
    super::super::store::storage::ensure_state_layout(state_root)?;
    super::super::store::writers::write_ingress_envelope_and_verify(state_root, incoming.topic, &envelope)?;
    super::super::store::storage::import_artifact(state_root, value)?;
    let delivered = super::super::checks::delivery::deliver_control_ingress_with_root(
        state_root,
        super::super::checks::delivery::IngressEnvelopeTarget {
            topic: incoming.topic,
            envelope_ref: &envelope.envelope_ref,
        },
        Some(incoming.delivered_from),
    )?;
    let ingress_decision = super::super::ops::draining::ingress_receipt_decision(&delivered.ingress_receipt_value)?;
    if ingress_decision != "pass" {
        diagnostics.push(format!("node control live ingress delivery decision {ingress_decision}"));
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let receipt_value = super::super::encoding::transports::live_transport_receipt_value(
        &super::super::encoding::transports::LiveTransportReceiptValueInput {
            operation: "receive",
            decision,
            node_id: incoming.receiver_node,
            delivered_from: Some(incoming.delivered_from),
            envelope: &envelope,
            ingress_receipt_ref: Some(&delivered.ingress_receipt_ref),
            topology_profile_ref: None,
            transport_profile_ref: None,
            effective_max_attempts: None,
            effective_join_timeout_ms: None,
            diagnostics: &diagnostics,
        },
    )?;
    let transport_receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    super::super::store::storage::write_preserves(
        state_root,
        &super::super::store::paths::control_live_transport_receipt_path(
            &envelope.envelope_ref,
            super::super::store::paths::LiveTransportReceiptOp::Receive,
        )?,
        &receipt_value,
    )?;
    super::super::store::storage::import_artifact(state_root, &receipt_value)?;
    debug_assert!(!transport_receipt_ref.is_empty());
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    Ok(super::super::vocabulary::transits::ControlLiveIngressReceive {
        envelope_ref: envelope.envelope_ref,
        transport_receipt_ref,
        transport_receipt_value: receipt_value,
        ingress_receipt_ref: delivered.ingress_receipt_ref,
        ingress_receipt_value: delivered.ingress_receipt_value,
        has_enqueued: delivered.has_enqueued,
    })
}

fn receive_control_live_ingress_bytes_with_root(
    state_root: &crate::node_state::DirectoryRoot,
    incoming: IncomingLiveBytes<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveIngressReceive> {
    let (value, envelope) = authenticate_live_ingress_bytes(state_root, &incoming)?;
    persist_and_deliver_live_ingress(state_root, &incoming, &value, envelope)
}
