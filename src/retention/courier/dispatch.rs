//! Live sends of a remote-clearance request or response over the node control-plane ingress.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

type RequestSendInput<'a> = super::inputs::RemoteGcClearanceLiveRequestSendInput<'a>;
type ResponseSendInput<'a> = super::inputs::RemoteGcClearanceLiveResponseSendInput<'a>;

pub async fn send_remote_gc_clearance_live_request(
    input: RequestSendInput<'_>,
) -> crate::failures::Result<super::inputs::RemoteGcClearanceLiveRequestSend> {
    let retention_root = super::super::stockroom::open_capability_retention_root(input.root)?;
    super::super::stockroom::ensure_store(&retention_root)?;
    super::admit::validate_request_send(&input)?;
    let request = super::super::entry::clearing::store_remote_gc_clearance_request_with_root(
        &retention_root,
        &molten_retention_core::peer::ask::RemoteGcClearanceRequestInput {
            requester_ref: input.requester_ref,
            peer_ref: input.peer_ref,
            object_ref: input.object_ref,
            object_kind: input.object_kind,
            retention_class: input.retention_class,
            action: input.action,
            remote_ref: input.remote_ref,
            policy_ref: input.policy_ref,
            authority_ref: input.authority_ref,
            evidence_refs: input.retention_evidence_refs,
        },
    )?;
    let control_evidence = molten_retention_core::guard::refs_with_extra(
        input.transport_evidence_refs,
        std::slice::from_ref(&request.request_ref),
        "retention live request transport evidence ref",
    )?;
    let (control_ref, control_value) = super::evidence::control_request_value(&super::evidence::ControlRequestInput {
        target_ref: &request.request_ref,
        payload_ref: None,
        authority_refs: input.authority_refs,
        policy_refs: input.policy_refs,
        resource_refs: input.resource_refs,
        evidence_refs: &control_evidence,
    })?;
    let send = crate::daemon_core::send_control_live_ingress(&crate::daemon_core::ControlLiveSendInput {
        state_root: input.requester_node_root,
        request_value: &control_value,
        receiver_ticket_value: input.peer_ticket_value,
        from_peer: input.requester_node_id,
        sequence: input.sequence,
        expected_operation_ref: None,
        expected_receiver_node: Some(input.peer_node_id),
        expected_topic: Some(input.topic),
        expected_endpoint: None,
        topology_profile: None,
        transport_profile: None,
        max_attempts: input.max_attempts,
        peer_bootstrap_refs: input.peer_bootstrap_refs,
        authority_refs: input.authority_refs,
        policy_refs: input.policy_refs,
        resource_refs: input.resource_refs,
        evidence_refs: &control_evidence,
        join_timeout_ms: input.join_timeout_ms,
        bind_addr: None,
    })
    .await?;
    debug_assert!(!control_ref.is_empty());
    debug_assert!(!request.request_ref.is_empty());
    Ok(super::inputs::RemoteGcClearanceLiveRequestSend {
        request,
        control_ref,
        control_value,
        send,
    })
}

pub async fn send_remote_gc_clearance_live_response(
    input: ResponseSendInput<'_>,
) -> crate::failures::Result<super::inputs::RemoteGcClearanceLiveResponseSend> {
    let retention_root = super::super::stockroom::open_capability_retention_root(input.root)?;
    super::super::stockroom::ensure_store(&retention_root)?;
    let request_value = input.request_value.packed()?;
    super::admit::validate_response_send(&input, &request_value)?;
    let request = molten_retention_core::peer::ask::parse_remote_gc_clearance_request(&request_value)?;
    let response = super::super::entry::clearing::store_remote_gc_clearance_response_with_root(
        super::super::entry::clearing::RemoteGcClearanceResponseInput {
            root: &retention_root,
            request_value: &request_value,
            evidence_refs: input.response_evidence_refs,
            retained_refs: input.retained_refs,
            is_current: input.is_current,
            revoked_refs: input.revoked_refs,
            diagnostics: input.response_diagnostics,
        },
    )?;
    let control_evidence = molten_retention_core::guard::refs_with_extra(
        input.transport_evidence_refs,
        &[request.request_ref.clone(), response.response_ref.clone()],
        "retention live response transport evidence ref",
    )?;
    let (control_ref, control_value) = super::evidence::control_request_value(&super::evidence::ControlRequestInput {
        target_ref: &response.response_ref,
        payload_ref: Some(&request.request_ref),
        authority_refs: input.authority_refs,
        policy_refs: input.policy_refs,
        resource_refs: input.resource_refs,
        evidence_refs: &control_evidence,
    })?;
    let send = crate::daemon_core::send_control_live_ingress(&crate::daemon_core::ControlLiveSendInput {
        state_root: input.peer_node_root,
        request_value: &control_value,
        receiver_ticket_value: input.requester_ticket_value,
        from_peer: input.peer_node_id,
        sequence: input.sequence,
        expected_operation_ref: None,
        expected_receiver_node: Some(input.requester_node_id),
        expected_topic: Some(input.topic),
        expected_endpoint: None,
        topology_profile: None,
        transport_profile: None,
        max_attempts: input.max_attempts,
        peer_bootstrap_refs: input.peer_bootstrap_refs,
        authority_refs: input.authority_refs,
        policy_refs: input.policy_refs,
        resource_refs: input.resource_refs,
        evidence_refs: &control_evidence,
        join_timeout_ms: input.join_timeout_ms,
        bind_addr: None,
    })
    .await?;
    debug_assert!(!control_ref.is_empty());
    debug_assert!(!response.response_ref.is_empty());
    Ok(super::inputs::RemoteGcClearanceLiveResponseSend {
        response,
        control_ref,
        control_value,
        send,
    })
}
