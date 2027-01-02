use super::*;

#[derive(Debug, Default)]
pub(super) struct Progress {
    pub(super) sent_bytes: u64,
    pub(super) received_bytes: u64,
    pub(super) sent_frames: u64,
    pub(super) received_frames: u64,
    pub(super) local_consumed_bytes: u64,
    pub(super) is_open_started: bool,
    pub(super) submitted: bool,
    pub(super) acknowledged_bytes: u64,
    pub(super) deny_code: Option<&'static str>,
    pub(super) authority_ref: Option<String>,
}

pub(super) struct Input<'a> {
    pub(super) descriptor_ref: &'a str,
    pub(super) request: &'a DirectStreamRequest,
    pub(super) peer: &'a DirectPeerBinding,
    pub(super) actual_peer: Option<&'a str>,
    pub(super) contract_ref: &'a str,
    pub(super) progress: &'a Progress,
    pub(super) terminal: DirectStreamTerminal,
    pub(super) path: DirectStreamPath,
    pub(super) duration_ms: u64,
    pub(super) is_reset: bool,
    pub(super) is_cleanup: bool,
}

/// Opening the protected service may already have had an effect, so it is
/// uncertain like consumption, submission or a protected write.
fn classify_delivery(terminal: DirectStreamTerminal, progress: &Progress) -> DeliveryOutcome {
    if terminal == DirectStreamTerminal::Clean {
        return DeliveryOutcome::Delivered;
    }
    let has_outbound_effect = progress.is_open_started || progress.submitted;
    let has_byte_progress = progress.local_consumed_bytes != 0 || progress.received_bytes != 0;
    if has_outbound_effect || has_byte_progress {
        DeliveryOutcome::Uncertain
    } else {
        DeliveryOutcome::NotDelivered
    }
}

pub(super) fn build(input: Input<'_>) -> molten_transport_fabric::fabric::BoundaryResult<Evidence> {
    let progress = input.progress;
    let delivery = classify_delivery(input.terminal, progress);
    let value = molten_preserves_shell::record("fabric-direct-stream-evidence-v1", vec![
        molten_preserves_shell::string("molten.fabric.transport.direct-stream-evidence.v1"),
        molten_preserves_shell::string(input.descriptor_ref),
        molten_preserves_shell::string(&input.request.request_ref),
        molten_preserves_shell::string(&input.request.operation_ref),
        molten_preserves_shell::string(&input.request.resource_ref),
        molten_preserves_shell::string(input.contract_ref),
        molten_preserves_shell::string(input.actual_peer.unwrap_or("not-authenticated")),
        molten_preserves_shell::string(&input.peer.peer_context_ref),
        molten_preserves_shell::string(&input.peer.service_id),
        molten_preserves_shell::string(&input.peer.alpn),
        molten_preserves_shell::u64_value(input.peer.generation),
        molten_preserves_shell::string(input.peer.remote_role.as_str()),
        molten_preserves_shell::string(delivery.as_str()),
        molten_preserves_shell::string(input.terminal.as_str()),
        molten_preserves_shell::string(input.path.as_str()),
        molten_preserves_shell::u64_value(progress.sent_bytes),
        molten_preserves_shell::u64_value(progress.received_bytes),
        molten_preserves_shell::u64_value(progress.sent_frames),
        molten_preserves_shell::u64_value(progress.received_frames),
        molten_preserves_shell::u64_value(progress.local_consumed_bytes),
        molten_preserves_shell::u64_value(progress.acknowledged_bytes),
        molten_preserves_shell::u64_value(input.duration_ms),
        molten_preserves_shell::u64_value(0),
        molten_preserves_shell::string(if input.is_reset {
            "reset-observed"
        } else {
            "no-reset-observed"
        }),
        molten_preserves_shell::string(if input.is_cleanup {
            "cleanup-observed"
        } else {
            "cleanup-unobserved"
        }),
        molten_preserves_shell::string(progress.deny_code.unwrap_or("no-receive-denial")),
        molten_preserves_shell::string(progress.authority_ref.as_deref().unwrap_or("no-operation-authority")),
        molten_preserves_shell::string("no-relay-or-discovery-fallback"),
        molten_preserves_shell::string("not-two-host-qualification"),
        molten_preserves_shell::string("not-kiln-or-vm-migration-qualification"),
        molten_preserves_shell::string("transport-ack-not-durable-publication-or-resume-authority"),
    ]);
    let evidence_ref = molten_preserves_shell::canonical_hash(&value).map_err(port_error)?;
    debug_assert!(!evidence_ref.is_empty());
    debug_assert!(!input.descriptor_ref.is_empty());
    Ok(Evidence {
        delivery,
        terminal: input.terminal,
        sent_bytes: progress.sent_bytes,
        received_bytes: progress.received_bytes,
        sent_frames: progress.sent_frames,
        received_frames: progress.received_frames,
        local_consumed_bytes: progress.local_consumed_bytes,
        automatic_retry_count: 0,
        reset_observed: input.is_reset,
        cleanup_observed: input.is_cleanup,
        actual_path: input.path,
        duration_ms: input.duration_ms,
        evidence_ref,
        value,
    })
}

pub(super) fn contract_ref(
    profile: &Profile,
    protocol: &ProtocolDescriptor,
    bounds: &DirectStreamBounds,
) -> molten_transport_fabric::fabric::BoundaryResult<String> {
    let value = molten_preserves_shell::record("fabric-direct-stream-contract-v1", vec![
        molten_preserves_shell::string(&profile.profile_ref),
        molten_preserves_shell::string(&protocol.protocol_id),
        molten_preserves_shell::string(&protocol.version),
        molten_preserves_shell::string(&protocol.alpn),
        molten_preserves_shell::string(&protocol.service_id),
        molten_preserves_shell::u64_value(protocol.generation),
        molten_preserves_shell::u64_value(bounds.max_connections),
        molten_preserves_shell::u64_value(bounds.max_frame_bytes),
        molten_preserves_shell::u64_value(bounds.max_total_bytes),
        molten_preserves_shell::u64_value(bounds.max_frames),
        molten_preserves_shell::u64_value(bounds.max_buffered_bytes),
        molten_preserves_shell::u64_value(bounds.idle_timeout_ms),
        molten_preserves_shell::u64_value(bounds.total_timeout_ms),
        molten_preserves_shell::u64_value(bounds.cleanup_timeout_ms),
    ]);
    molten_preserves_shell::canonical_hash(&value).map_err(port_error)
}

pub(super) fn operation_binding(
    request: &DirectStreamRequest,
    contract: &str,
) -> molten_transport_fabric::fabric::BoundaryResult<[u8; 32]> {
    let value = molten_preserves_shell::record("fabric-direct-stream-operation-v1", vec![
        molten_preserves_shell::string(&request.request_ref),
        molten_preserves_shell::string(&request.operation_ref),
        molten_preserves_shell::string(&request.resource_ref),
        molten_preserves_shell::u64_value(request.generation),
        molten_preserves_shell::string(contract),
    ]);
    let reference = molten_preserves_shell::canonical_hash(&value).map_err(port_error)?;
    let digest = reference
        .strip_prefix("blake3:")
        .ok_or_else(|| molten_transport_fabric::fabric::BoundaryError::malformed("operation identity prefix"))?;
    let mut bytes = [0_u8; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digest[index.saturating_mul(2)..index.saturating_mul(2).saturating_add(2)], 16)
            .map_err(port_error)?;
    }
    Ok(bytes)
}
