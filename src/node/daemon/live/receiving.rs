//! Live ingress receipt from gossip events and raw bytes.

pub fn receive_control_live_ingress_event(
    state_root: &std::path::Path,
    event: &iroh_gossip::api::Event,
    topic: &str,
    receiver_node: &str,
) -> crate::failures::Result<Option<super::super::vocabulary::transits::ControlLiveIngressReceive>> {
    let state_root = crate::node_state::DirectoryRoot::open(state_root)?;
    receive_control_live_ingress_event_with_root(&state_root, event, topic, receiver_node)
}

pub(in super::super) fn receive_control_live_ingress_event_with_root(
    state_root: &crate::node_state::DirectoryRoot,
    event: &iroh_gossip::api::Event,
    topic: &str,
    receiver_node: &str,
) -> crate::failures::Result<Option<super::super::vocabulary::transits::ControlLiveIngressReceive>> {
    match event {
        iroh_gossip::api::Event::Received(message) => receive_control_live_ingress_bytes_with_root(
            state_root,
            topic,
            receiver_node,
            &format!("iroh:{}", message.delivered_from),
            message.content.as_ref(),
        )
        .map(Some),
        iroh_gossip::api::Event::NeighborUp(_)
        | iroh_gossip::api::Event::NeighborDown(_)
        | iroh_gossip::api::Event::Lagged => Ok(None),
        _ => Ok(None),
    }
}

/// Fail-closed event handler for long-lived listeners (`scan_events`): drops malformed,
/// unauthenticated, or spoofed packets in memory with ZERO disk writes and returns `Ok(None)` so a
/// hostile packet NEVER terminates or aborts the listener loop.
pub(in super::super) fn try_receive_admitted_live_ingress_event(
    state_root: &crate::node_state::DirectoryRoot,
    event: &iroh_gossip::api::Event,
    topic: &str,
    receiver_node: &str,
) -> crate::failures::Result<Option<super::super::vocabulary::transits::ControlLiveIngressReceive>> {
    let iroh_gossip::api::Event::Received(message) = event else {
        return Ok(None);
    };
    let delivered_from = format!("iroh:{}", message.delivered_from);
    match receive_control_live_ingress_bytes_with_root(
        state_root,
        topic,
        receiver_node,
        &delivered_from,
        message.content.as_ref(),
    ) {
        Ok(received) => {
            let decision = super::super::service::draining::ingress_receipt_decision(&received.ingress_receipt_value)?;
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
    super::super::state::storage::validate_state_root(input.state_root)?;
    receive_control_live_ingress_bytes_with_root(
        &state_root,
        input.topic,
        input.receiver_node,
        input.delivered_from,
        input.bytes,
    )
}

fn receive_control_live_ingress_bytes_with_root(
    state_root: &crate::node_state::DirectoryRoot,
    topic: &str,
    receiver_node: &str,
    delivered_from: &str,
    bytes: &[u8],
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveIngressReceive> {
    // Phase 1 (strictly in-memory / read-only, ZERO disk writes):
    // Validate QUIC transport identity (`delivered_from`), parse canonical Preserves envelope,
    // verify node target, cryptographically bind `delivered_from` to the admitted peer's pinned
    // `iroh::EndpointId`, and verify authority delegation BEFORE touching disk.
    super::super::state::storage::validate_node_id(topic)?;
    super::super::state::storage::validate_node_id(receiver_node)?;
    super::super::listen::endpoints::validate_iroh_endpoint_id(delivered_from)?;
    let value = crate::codec::parse_canonical_bytes(bytes)?;
    let envelope = super::super::preflight::delivery::parse_control_ingress_envelope(&value)?;
    let mut diagnostics =
        super::super::live::inbound::live_receive_diagnostics(topic, receiver_node, delivered_from, &envelope);
    if diagnostics.is_empty() {
        let identity = crate::credential::parse_identity(&super::super::state::storage::read_preserves(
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
            Some(delivered_from),
        )?);
    }
    if diagnostics.is_empty() {
        let (_grant_ref, authority_diagnostics) = super::super::trust::mandates::check_live_authority_delegation(
            state_root,
            &envelope,
            Some(delivered_from),
        )?;
        diagnostics.extend(authority_diagnostics);
    }
    if !diagnostics.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node control live ingress rejected in memory before disk write (delivered_from={delivered_from}): {}",
            diagnostics.join("; ")
        )));
    }

    // Phase 2 (post-authentication persistence & delivery):
    super::super::state::storage::ensure_state_layout(state_root)?;
    super::super::state::writers::write_ingress_envelope_and_verify(state_root, topic, &envelope)?;
    super::super::state::storage::import_artifact(state_root, &value)?;
    let delivered = super::super::preflight::delivery::deliver_control_ingress_with_root(
        state_root,
        topic,
        &envelope.envelope_ref,
        Some(delivered_from),
    )?;
    let ingress_decision = super::super::service::draining::ingress_receipt_decision(&delivered.ingress_receipt_value)?;
    if ingress_decision != "pass" {
        diagnostics.push(format!("node control live ingress delivery decision {ingress_decision}"));
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let receipt_value = super::super::encoding::transports::live_transport_receipt_value(
        &super::super::encoding::transports::LiveTransportReceiptValueInput {
            operation: "receive",
            decision,
            node_id: receiver_node,
            delivered_from: Some(delivered_from),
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
    super::super::state::storage::write_preserves(
        state_root,
        &super::super::state::paths::control_live_transport_receipt_path(&envelope.envelope_ref, "receive")?,
        &receipt_value,
    )?;
    super::super::state::storage::import_artifact(state_root, &receipt_value)?;
    Ok(super::super::vocabulary::transits::ControlLiveIngressReceive {
        envelope_ref: envelope.envelope_ref,
        transport_receipt_ref,
        transport_receipt_value: receipt_value,
        ingress_receipt_ref: delivered.ingress_receipt_ref,
        ingress_receipt_value: delivered.ingress_receipt_value,
        has_enqueued: delivered.has_enqueued,
    })
}
