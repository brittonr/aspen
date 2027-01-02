//! Duplicate and denied live send receipts.

#[derive(Debug)]
pub(in super::super) struct DeniedLiveSendInput<'a> {
    pub(in super::super) input: &'a super::super::vocabulary::offers::ControlLiveSendInput<'a>,
    pub(in super::super) state_root: Option<&'a crate::node_state::DirectoryRoot>,
    pub(in super::super) ticket: &'a super::super::access::entitlements::ControlLiveTicket,
    pub(in super::super) envelope: super::super::vocabulary::transits::ControlIngressEnvelope,
    pub(in super::super) diagnostics: Vec<String>,
    pub(in super::super) retry_receipt_refs: Vec<String>,
    pub(in super::super) retry_receipt_values: Vec<preserves::IOValue>,
}

pub(in super::super) fn duplicate_control_live_send(
    input: &super::super::vocabulary::offers::ControlLiveSendInput<'_>,
    state_root: &crate::node_state::DirectoryRoot,
    ticket: &super::super::access::entitlements::ControlLiveTicket,
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
) -> crate::failures::Result<Option<super::super::vocabulary::transits::ControlLiveSend>> {
    let (transport_receipt_value, transport_receipt_ref, send_receipt_ref) =
        pass_send_receipt_refs(input, ticket, envelope)?;
    let send_path = super::super::store::paths::control_live_send_receipt_path(&send_receipt_ref)?;
    if !state_root.try_exists(&send_path)? {
        return Ok(None);
    }
    let prior_send_value = super::super::store::storage::read_preserves(state_root, &send_path)?;
    let prior_send = super::super::records::receipts::parse_control_live_send_receipt(&prior_send_value)?;
    if prior_send.receipt_ref != send_receipt_ref {
        return Err(crate::failures::Failure::invalid_harness("node control live send prior receipt path is stale"));
    }
    if prior_send.decision != "pass" || prior_send.envelope_ref != envelope.envelope_ref {
        return Ok(None);
    }
    let diagnostics = vec![format!(
        "node control live send duplicate operation {} reused prior send receipt {send_receipt_ref}",
        envelope.operation_ref
    )];
    let duplicate_receipt_value = super::super::encoding::sends::live_send_duplicate_receipt_value(
        &super::super::encoding::sends::LiveSendDuplicateReceiptValueInput {
            from_peer: input.from_peer,
            ticket,
            envelope,
            prior_send_receipt_ref: &send_receipt_ref,
            diagnostics: &diagnostics,
        },
    )?;
    let duplicate_receipt_ref = crate::codec::canonical_hash(&duplicate_receipt_value)?;
    super::super::store::storage::write_preserves(
        state_root,
        &super::super::store::paths::control_live_send_duplicate_receipt_path(&duplicate_receipt_ref)?,
        &duplicate_receipt_value,
    )?;
    super::super::store::storage::import_artifact(state_root, &duplicate_receipt_value)?;
    debug_assert_eq!(prior_send.receipt_ref, send_receipt_ref);
    debug_assert!(!duplicate_receipt_ref.is_empty());
    Ok(Some(super::super::vocabulary::transits::ControlLiveSend {
        envelope_ref: envelope.envelope_ref.clone(),
        envelope_value: envelope.value.clone(),
        operation_ref: envelope.operation_ref.clone(),
        receiver_ticket_ref: ticket.ticket_ref.clone(),
        receiver_endpoint_id: ticket.live_endpoint_id.clone(),
        transport_receipt_ref: Some(transport_receipt_ref),
        transport_receipt_value: Some(transport_receipt_value),
        retry_receipt_refs: Vec::new(),
        retry_receipt_values: Vec::new(),
        duplicate_receipt_ref: Some(duplicate_receipt_ref),
        duplicate_receipt_value: Some(duplicate_receipt_value),
        send_receipt_ref,
        send_receipt_value: prior_send_value,
    }))
}

/// The transport receipt and the send receipt ref that a passing first send of this envelope would
/// have recorded.
fn pass_send_receipt_refs(
    input: &super::super::vocabulary::offers::ControlLiveSendInput<'_>,
    ticket: &super::super::access::entitlements::ControlLiveTicket,
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
) -> crate::failures::Result<(preserves::IOValue, String, String)> {
    let transport_receipt_value = super::super::encoding::transports::live_transport_receipt_value(
        &super::super::encoding::transports::LiveTransportReceiptValueInput {
            operation: "publish",
            decision: "pass",
            node_id: input.from_peer,
            delivered_from: None,
            envelope,
            ingress_receipt_ref: None,
            topology_profile_ref: super::super::checks::tuning::selected_topology_profile_ref(input),
            transport_profile_ref: super::super::checks::tuning::selected_transport_profile_ref(input),
            effective_max_attempts: Some(super::super::checks::tuning::effective_live_send_max_attempts(input)),
            effective_join_timeout_ms: Some(super::super::checks::tuning::effective_live_send_join_timeout_ms(input)),
            diagnostics: &[],
        },
    )?;
    let transport_receipt_ref = crate::codec::canonical_hash(&transport_receipt_value)?;
    let send_receipt_value = super::super::encoding::sends::live_send_receipt_value(
        &super::super::encoding::sends::LiveSendReceiptValueInput {
            decision: "pass",
            from_peer: input.from_peer,
            ticket,
            envelope,
            transport_receipt_ref: Some(&transport_receipt_ref),
            topology_profile_ref: super::super::checks::tuning::selected_topology_profile_ref(input),
            transport_profile_ref: super::super::checks::tuning::selected_transport_profile_ref(input),
            effective_max_attempts: super::super::checks::tuning::effective_live_send_max_attempts(input),
            effective_join_timeout_ms: super::super::checks::tuning::effective_live_send_join_timeout_ms(input),
            diagnostics: &[],
        },
    )?;
    let send_receipt_ref = crate::codec::canonical_hash(&send_receipt_value)?;
    debug_assert!(!transport_receipt_ref.is_empty());
    debug_assert!(!send_receipt_ref.is_empty());
    Ok((transport_receipt_value, transport_receipt_ref, send_receipt_ref))
}

pub(in super::super) fn denied_control_live_send_with_diagnostics(
    denied: DeniedLiveSendInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveSend> {
    let send_receipt_value = super::super::encoding::sends::live_send_receipt_value(
        &super::super::encoding::sends::LiveSendReceiptValueInput {
            decision: "deny",
            from_peer: denied.input.from_peer,
            ticket: denied.ticket,
            envelope: &denied.envelope,
            transport_receipt_ref: None,
            topology_profile_ref: super::super::checks::tuning::selected_topology_profile_ref(denied.input),
            transport_profile_ref: super::super::checks::tuning::selected_transport_profile_ref(denied.input),
            effective_max_attempts: super::super::checks::tuning::effective_live_send_max_attempts(denied.input),
            effective_join_timeout_ms: super::super::checks::tuning::effective_live_send_join_timeout_ms(denied.input),
            diagnostics: &denied.diagnostics,
        },
    )?;
    let send_receipt_ref = crate::codec::canonical_hash(&send_receipt_value)?;
    if let Some(state_root) = denied.state_root {
        super::super::store::storage::import_artifact(state_root, denied.input.receiver_ticket_value)?;
        super::super::store::writers::write_ingress_envelope_and_verify(
            state_root,
            &denied.ticket.topic,
            &denied.envelope,
        )?;
        super::super::store::storage::import_artifact(state_root, &denied.envelope.value)?;
        super::super::store::storage::write_preserves(
            state_root,
            &super::super::store::paths::control_live_send_receipt_path(&send_receipt_ref)?,
            &send_receipt_value,
        )?;
        super::super::store::storage::import_artifact(state_root, &send_receipt_value)?;
    }
    debug_assert!(!send_receipt_ref.is_empty());
    debug_assert_eq!(denied.retry_receipt_refs.len(), denied.retry_receipt_values.len());
    Ok(super::super::vocabulary::transits::ControlLiveSend {
        envelope_ref: denied.envelope.envelope_ref,
        envelope_value: denied.envelope.value,
        operation_ref: denied.envelope.operation_ref,
        receiver_ticket_ref: denied.ticket.ticket_ref.clone(),
        receiver_endpoint_id: denied.ticket.live_endpoint_id.clone(),
        transport_receipt_ref: None,
        transport_receipt_value: None,
        retry_receipt_refs: denied.retry_receipt_refs,
        retry_receipt_values: denied.retry_receipt_values,
        duplicate_receipt_ref: None,
        duplicate_receipt_value: None,
        send_receipt_ref,
        send_receipt_value,
    })
}
