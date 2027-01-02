//! Live send orchestration and its finish step.

pub async fn send_control_live_ingress(
    input: &super::super::vocabulary::offers::ControlLiveSendInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveSend> {
    let state_root = input.state_root.map(crate::node_state::DirectoryRoot::open).transpose()?;
    send_control_live_ingress_with_root(input, state_root.as_ref()).await
}

fn deny_send_without_retries(
    input: &super::super::vocabulary::offers::ControlLiveSendInput<'_>,
    state_root: Option<&crate::node_state::DirectoryRoot>,
    ticket: &super::super::access::entitlements::ControlLiveTicket,
    envelope: super::super::vocabulary::transits::ControlIngressEnvelope,
    diagnostics: Vec<String>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveSend> {
    super::super::online::duplicates::denied_control_live_send_with_diagnostics(
        super::super::online::duplicates::DeniedLiveSendInput {
            input,
            state_root,
            ticket,
            envelope,
            diagnostics,
            retry_receipt_refs: Vec::new(),
            retry_receipt_values: Vec::new(),
        },
    )
}

pub(in super::super) async fn send_control_live_ingress_with_root(
    input: &super::super::vocabulary::offers::ControlLiveSendInput<'_>,
    state_root: Option<&crate::node_state::DirectoryRoot>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveSend> {
    type DeniedInput<'a> = super::super::online::duplicates::DeniedLiveSendInput<'a>;
    super::super::checks::vetting::validate_send_input(input, state_root)?;
    let ticket = super::super::access::issuance::parse_control_live_ticket(input.receiver_ticket_value)?;
    let envelope = super::super::checks::vetting::send_envelope(input, &ticket)?;
    if let Some(operation_ref) = input.expected_operation_ref
        && operation_ref != envelope.operation_ref
    {
        let diagnostics = vec![format!(
            "node control live send operation-id {operation_ref} does not match derived {}",
            envelope.operation_ref
        )];
        return deny_send_without_retries(input, state_root, &ticket, envelope, diagnostics);
    }
    let receiver_addr = match super::super::checks::vetting::send_receiver_addr(input, state_root, &ticket, &envelope)?
    {
        Ok(addr) => addr,
        Err(diagnostics) => {
            return deny_send_without_retries(input, state_root, &ticket, envelope, diagnostics);
        }
    };
    if let Some(state_root) = state_root
        && let Some(duplicate) =
            super::super::online::duplicates::duplicate_control_live_send(input, state_root, &ticket, &envelope)?
    {
        return Ok(duplicate);
    }
    let retries =
        super::super::online::backoff::publish_with_retries(input, state_root, &receiver_addr, &ticket, &envelope)
            .await?;
    let Some(published) = retries.published else {
        return super::super::online::duplicates::denied_control_live_send_with_diagnostics(DeniedInput {
            input,
            state_root,
            ticket: &ticket,
            envelope,
            diagnostics: retries.diagnostics,
            retry_receipt_refs: retries.retry_receipt_refs,
            retry_receipt_values: retries.retry_receipt_values,
        });
    };
    debug_assert!(!published.transport_receipt_ref.is_empty());
    debug_assert_eq!(retries.retry_receipt_refs.len(), retries.retry_receipt_values.len());
    finish_send(FinishSendInput {
        input,
        state_root,
        ticket: &ticket,
        envelope,
        published,
        retry_receipt_refs: retries.retry_receipt_refs,
        retry_receipt_values: retries.retry_receipt_values,
    })
}

#[derive(Debug)]
pub(in super::super) struct SendRetryOutcome {
    pub(in super::super) published: Option<super::super::vocabulary::transits::ControlLiveIngressPublish>,
    pub(in super::super) retry_receipt_refs: Vec<String>,
    pub(in super::super) retry_receipt_values: Vec<preserves::IOValue>,
    pub(in super::super) diagnostics: Vec<String>,
}

#[derive(Debug)]
struct FinishSendInput<'a> {
    input: &'a super::super::vocabulary::offers::ControlLiveSendInput<'a>,
    state_root: Option<&'a crate::node_state::DirectoryRoot>,
    ticket: &'a super::super::access::entitlements::ControlLiveTicket,
    envelope: super::super::vocabulary::transits::ControlIngressEnvelope,
    published: super::super::vocabulary::transits::ControlLiveIngressPublish,
    retry_receipt_refs: Vec<String>,
    retry_receipt_values: Vec<preserves::IOValue>,
}

fn finish_send(
    input: FinishSendInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveSend> {
    let send_receipt_value = super::super::encoding::sends::live_send_receipt_value(
        &super::super::encoding::sends::LiveSendReceiptValueInput {
            decision: "pass",
            from_peer: input.input.from_peer,
            ticket: input.ticket,
            envelope: &input.envelope,
            transport_receipt_ref: Some(&input.published.transport_receipt_ref),
            topology_profile_ref: super::super::checks::tuning::selected_topology_profile_ref(input.input),
            transport_profile_ref: super::super::checks::tuning::selected_transport_profile_ref(input.input),
            effective_max_attempts: super::super::checks::tuning::effective_live_send_max_attempts(input.input),
            effective_join_timeout_ms: super::super::checks::tuning::effective_live_send_join_timeout_ms(input.input),
            diagnostics: &[],
        },
    )?;
    let send_receipt_ref = crate::codec::canonical_hash(&send_receipt_value)?;
    if let Some(state_root) = input.state_root {
        super::super::store::storage::import_artifact(state_root, input.input.receiver_ticket_value)?;
        super::super::store::writers::write_ingress_envelope_and_verify(
            state_root,
            &input.ticket.topic,
            &input.envelope,
        )?;
        super::super::store::storage::import_artifact(state_root, &input.envelope.value)?;
        super::super::store::storage::write_preserves(
            state_root,
            &super::super::store::paths::control_live_transport_receipt_path(
                &input.envelope.envelope_ref,
                super::super::store::paths::LiveTransportReceiptOp::Send,
            )?,
            &input.published.transport_receipt_value,
        )?;
        super::super::store::storage::import_artifact(state_root, &input.published.transport_receipt_value)?;
        super::super::store::storage::write_preserves(
            state_root,
            &super::super::store::paths::control_live_send_receipt_path(&send_receipt_ref)?,
            &send_receipt_value,
        )?;
        super::super::store::storage::import_artifact(state_root, &send_receipt_value)?;
    }
    debug_assert!(!send_receipt_ref.is_empty());
    debug_assert_eq!(input.retry_receipt_refs.len(), input.retry_receipt_values.len());
    Ok(super::super::vocabulary::transits::ControlLiveSend {
        envelope_ref: input.envelope.envelope_ref,
        envelope_value: input.envelope.value,
        operation_ref: input.envelope.operation_ref,
        receiver_ticket_ref: input.ticket.ticket_ref.clone(),
        receiver_endpoint_id: input.ticket.live_endpoint_id.clone(),
        transport_receipt_ref: Some(input.published.transport_receipt_ref),
        transport_receipt_value: Some(input.published.transport_receipt_value),
        retry_receipt_refs: input.retry_receipt_refs,
        retry_receipt_values: input.retry_receipt_values,
        duplicate_receipt_ref: None,
        duplicate_receipt_value: None,
        send_receipt_ref,
        send_receipt_value,
    })
}
