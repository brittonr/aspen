pub(crate) fn build(input: super::super::command::control::IngressBuild) -> molten::failures::Result<()> {
    let super::super::command::control::IngressBuild {
        request,
        out,
        from_peer,
        to_node,
        topic,
        sequence,
        peer_bootstrap_refs,
        authority_refs,
        policy_refs,
        resource_refs,
        evidence_refs,
    } = input;
    let request_value = crate::app::shared::io::read_preserves_file(&request)?;
    let envelope = molten::daemon_core::control_ingress_envelope(&molten::daemon_core::ControlIngressEnvelopeInput {
        request_value: &request_value,
        from_peer: &from_peer,
        to_node: &to_node,
        topic: &topic,
        sequence,
        peer_bootstrap_refs: &peer_bootstrap_refs,
        authority_refs: &authority_refs,
        policy_refs: &policy_refs,
        resource_refs: &resource_refs,
        evidence_refs: &evidence_refs,
    })?;
    crate::app::shared::io::write_file(&out, &molten::codec::to_text(&envelope.value)?)?;
    println!(
        "node control ingress envelope={} request={} written to {}",
        envelope.envelope_ref,
        envelope.request.request_ref,
        out.display()
    );
    debug_assert!(!envelope.envelope_ref.is_empty());
    debug_assert!(out.exists());
    Ok(())
}

pub(crate) fn live_build(input: super::super::command::control::IngressLiveBuild) -> molten::failures::Result<()> {
    let super::super::command::control::IngressLiveBuild {
        request,
        out,
        from_peer,
        to_node,
        topic,
        sequence,
        peer_bootstrap_refs,
        authority_refs,
        policy_refs,
        resource_refs,
        evidence_refs,
    } = input;
    let request_value = crate::app::shared::io::read_preserves_file(&request)?;
    let envelope =
        molten::daemon_core::control_live_ingress_envelope(&molten::daemon_core::ControlIngressEnvelopeInput {
            request_value: &request_value,
            from_peer: &from_peer,
            to_node: &to_node,
            topic: &topic,
            sequence,
            peer_bootstrap_refs: &peer_bootstrap_refs,
            authority_refs: &authority_refs,
            policy_refs: &policy_refs,
            resource_refs: &resource_refs,
            evidence_refs: &evidence_refs,
        })?;
    crate::app::shared::io::write_file(&out, &molten::codec::to_text(&envelope.value)?)?;
    println!(
        "node control live ingress envelope={} request={} written to {}",
        envelope.envelope_ref,
        envelope.request.request_ref,
        out.display()
    );
    debug_assert!(!envelope.envelope_ref.is_empty());
    debug_assert!(out.exists());
    Ok(())
}

pub(crate) fn live_loopback(
    input: super::super::command::control::IngressLiveLoopback,
) -> molten::failures::Result<()> {
    let super::super::command::control::IngressLiveLoopback {
        state_root,
        request,
        from_peer,
        to_node,
        topic,
        sequence,
        peer_bootstrap_refs,
        authority_refs,
        policy_refs,
        resource_refs,
        evidence_refs,
        publish_receipt_out,
        receive_receipt_out,
    } = input;
    let request_value = crate::app::shared::io::read_preserves_file(&request)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(molten::failures::Failure::from)?;
    let loopback = runtime.block_on(molten::daemon_core::control_live_iroh_loopback(
        &molten::daemon_core::ControlLiveLoopbackInput {
            state_root: &state_root,
            request_value: &request_value,
            from_peer: &from_peer,
            to_node: &to_node,
            topic: &topic,
            sequence,
            peer_bootstrap_refs: &peer_bootstrap_refs,
            authority_refs: &authority_refs,
            policy_refs: &policy_refs,
            resource_refs: &resource_refs,
            evidence_refs: &evidence_refs,
        },
    ))?;
    if let Some(path) = publish_receipt_out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&loopback.publish_receipt_value)?)?;
    }
    crate::app::shared::io::emit_named_receipt(
        receive_receipt_out.as_ref(),
        "node control live transport receipt",
        &loopback.receive_receipt_value,
    )?;
    println!(
        "node control live ingress loopback envelope={} publish_receipt={} receive_receipt={} ingress_receipt={} enqueued={}",
        loopback.envelope_ref,
        loopback.publish_receipt_ref,
        loopback.receive_receipt_ref,
        loopback.ingress_receipt_ref,
        if loopback.has_enqueued { "yes" } else { "no" }
    );
    debug_assert!(!loopback.envelope_ref.is_empty());
    debug_assert!(!loopback.receive_receipt_ref.is_empty());
    Ok(())
}

pub(crate) fn live_send(input: super::super::command::control::IngressLiveSend) -> molten::failures::Result<()> {
    let values = LiveSendValues::read(&input)?;
    let sent = send_live(&input, &values)?;
    write_live_send_outputs(&input, &sent)?;
    Ok(())
}

struct LiveSendValues {
    request_value: preserves::IOValue,
    ticket_value: preserves::IOValue,
}

impl LiveSendValues {
    fn read(input: &super::super::command::control::IngressLiveSend) -> molten::failures::Result<Self> {
        let request_value = crate::app::shared::io::read_preserves_file(&input.request)?;
        let ticket_value = crate::app::shared::io::read_preserves_file(&input.ticket)?;
        Ok(Self {
            request_value,
            ticket_value,
        })
    }
}

fn send_live(
    input: &super::super::command::control::IngressLiveSend,
    values: &LiveSendValues,
) -> molten::failures::Result<molten::daemon_core::ControlLiveSend> {
    let ticket = molten::daemon_core::parse_control_live_ticket(&values.ticket_value)?;
    let default_profile_alpns = [molten::daemon_core::LIVE_CONTROL_INGRESS_TRANSPORT.to_string()];
    let profile_alpn_values = if input.topology_profile_alpns.is_empty() {
        default_profile_alpns.as_slice()
    } else {
        input.topology_profile_alpns.as_slice()
    };
    let profile_alpn_refs: Vec<&str> = profile_alpn_values.iter().map(String::as_str).collect();
    let topology_ticket_refs = vec![ticket.ticket_ref.clone()];
    let topology_peer_admission_refs = input.peer_bootstrap_refs.clone();
    let topology_profile =
        input.topology_profile_ref.as_deref().map(|profile_ref| molten::daemon_core::LiveTopologyProfile {
            profile_ref,
            expected_node: input.expected_node.as_deref().unwrap_or(&ticket.node_id),
            expected_peer: &input.from_peer,
            expected_topic: input.expected_topic.as_deref().unwrap_or(&ticket.topic),
            expected_endpoint: input.expected_endpoint.as_deref().or(Some(&ticket.live_endpoint_id)),
            allowed_alpns: &profile_alpn_refs,
            ticket_refs: &topology_ticket_refs,
            peer_admission_refs: &topology_peer_admission_refs,
            role: input.topology_profile_role.as_deref(),
        });
    let transport_profile =
        input.transport_profile_ref.as_deref().map(|profile_ref| molten::daemon_core::LiveTransportProfile {
            profile_ref,
            max_attempts: input.max_attempts,
            join_timeout_ms: input.join_timeout_ms,
            publish_timeout_ms: input.transport_profile_publish_timeout_ms.unwrap_or(input.join_timeout_ms),
            relay_preference: &input.transport_profile_relay,
        });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(molten::failures::Failure::from)?;
    debug_assert!(!ticket.ticket_ref.is_empty());
    debug_assert!(!profile_alpn_refs.is_empty());
    runtime.block_on(molten::daemon_core::send_control_live_ingress(&molten::daemon_core::ControlLiveSendInput {
        state_root: input.state_root.as_deref(),
        request_value: &values.request_value,
        receiver_ticket_value: &values.ticket_value,
        from_peer: &input.from_peer,
        sequence: input.sequence,
        expected_operation_ref: input.operation_id.as_deref(),
        expected_receiver_node: input.expected_node.as_deref(),
        expected_topic: input.expected_topic.as_deref(),
        expected_endpoint: input.expected_endpoint.as_deref(),
        topology_profile: topology_profile.as_ref(),
        transport_profile: transport_profile.as_ref(),
        max_attempts: input.max_attempts,
        peer_bootstrap_refs: &input.peer_bootstrap_refs,
        authority_refs: &input.authority_refs,
        policy_refs: &input.policy_refs,
        resource_refs: &input.resource_refs,
        evidence_refs: &input.evidence_refs,
        join_timeout_ms: input.join_timeout_ms,
        bind_addr: None,
    }))
}

fn write_live_send_outputs(
    input: &super::super::command::control::IngressLiveSend,
    sent: &molten::daemon_core::ControlLiveSend,
) -> molten::failures::Result<()> {
    write_optional_receipt(input.transport_receipt_out.as_ref(), sent.transport_receipt_value.as_ref())?;
    if let Some(dir) = input.retry_receipts_dir.as_ref() {
        std::fs::create_dir_all(dir).map_err(molten::failures::Failure::from)?;
        for (reference, value) in sent.retry_receipt_refs.iter().zip(sent.retry_receipt_values.iter()) {
            let path = dir.join(format!("{}.preserves", reference.replace(':', "-")));
            crate::app::shared::io::write_file(&path, &molten::codec::to_text(value)?)?;
        }
    }
    write_optional_receipt(input.duplicate_receipt_out.as_ref(), sent.duplicate_receipt_value.as_ref())?;
    crate::app::shared::io::emit_named_receipt(
        input.receipt_out.as_ref(),
        "node control live send receipt",
        &sent.send_receipt_value,
    )?;
    println!(
        "node control live ingress send envelope={} operation={} ticket={} endpoint={} transport_receipt={} send_receipt={} retries={} duplicate_receipt={}",
        sent.envelope_ref,
        sent.operation_ref,
        sent.receiver_ticket_ref,
        sent.receiver_endpoint_id,
        sent.transport_receipt_ref.as_deref().unwrap_or("none"),
        sent.send_receipt_ref,
        sent.retry_receipt_refs.len(),
        sent.duplicate_receipt_ref.as_deref().unwrap_or("none")
    );
    debug_assert!(!sent.envelope_ref.is_empty());
    debug_assert!(!sent.send_receipt_ref.is_empty());
    Ok(())
}

fn write_optional_receipt(
    path: Option<&std::path::PathBuf>,
    value: Option<&preserves::IOValue>,
) -> molten::failures::Result<()> {
    if let (Some(path), Some(value)) = (path, value) {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(value)?)?;
    }
    Ok(())
}

pub(crate) fn publish(input: super::super::command::control::IngressPublish) -> molten::failures::Result<()> {
    let envelope_value = crate::app::shared::io::read_preserves_file(&input.envelope)?;
    let published = molten::daemon_core::publish_control_ingress(&molten::daemon_core::ControlIngressPublishInput {
        state_root: &input.state_root,
        envelope_value: &envelope_value,
    })?;
    crate::app::shared::io::emit_named_receipt(
        input.receipt_out.as_ref(),
        "node control ingress receipt",
        &published.receipt_value,
    )?;
    println!(
        "node control ingress publish envelope={} receipt={} path={}",
        published.envelope_ref,
        published.receipt_ref,
        published.envelope_path.display()
    );
    debug_assert!(!published.envelope_ref.is_empty());
    debug_assert!(!published.receipt_ref.is_empty());
    Ok(())
}

#[path = "ingress/deliver.rs"]
pub(crate) mod send;
