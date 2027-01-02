//! Input checks for the live remote-clearance workflow, run before any send.

type Inputs<'a, Root> = super::inputs::RemoteGcClearanceLiveLoopbackInput<'a, Root>;

fn validate_refs(refs: &[String], label: &str) -> crate::failures::Result<()> {
    Ok(molten_retention_core::guard::validate_refs(refs, label)?)
}

fn validate_name(value: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> crate::failures::Result<()> {
    Ok(molten_retention_core::guard::validate_name(value, label)?)
}

fn validate_request(
    input: &molten_retention_core::peer::ask::RemoteGcClearanceRequestInput<'_>,
) -> crate::failures::Result<()> {
    Ok(molten_retention_core::peer::ask::validate_remote_gc_clearance_request_input(input)?)
}

struct RouteSpec<'a> {
    requester_node_id: &'a str,
    peer_node_id: &'a str,
    topic: &'a str,
}

fn validate_route(route: RouteSpec<'_>) -> crate::failures::Result<()> {
    validate_name(
        route.requester_node_id,
        molten_preserves_core::view::FieldLabel("retention live requester node id"),
    )?;
    validate_name(route.peer_node_id, molten_preserves_core::view::FieldLabel("retention live peer node id"))?;
    validate_name(route.topic, molten_preserves_core::view::FieldLabel("retention live topic"))
}

pub(super) fn validate_loopback<Root: ?Sized>(input: &Inputs<'_, Root>) -> crate::failures::Result<()> {
    validate_request(&molten_retention_core::peer::ask::RemoteGcClearanceRequestInput {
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
    })?;
    validate_refs(input.response_evidence_refs, "retention live response evidence ref")?;
    validate_refs(input.retained_refs, "retention live retained ref")?;
    validate_refs(input.revoked_refs, "retention live revoked ref")?;
    molten_retention_core::guard::ensure_diagnostic_count(
        input.response_diagnostics,
        "retention live response diagnostics",
    )?;
    validate_route(RouteSpec {
        requester_node_id: input.requester_node_id,
        peer_node_id: input.peer_node_id,
        topic: input.topic,
    })?;
    validate_refs(input.request_peer_bootstrap_refs, "retention live request peer bootstrap ref")?;
    validate_refs(input.request_authority_refs, "retention live request authority ref")?;
    validate_refs(input.request_policy_refs, "retention live request policy ref")?;
    validate_refs(input.request_resource_refs, "retention live request resource ref")?;
    validate_refs(input.request_transport_evidence_refs, "retention live request evidence ref")?;
    validate_refs(input.response_peer_bootstrap_refs, "retention live response peer bootstrap ref")?;
    validate_refs(input.response_authority_refs, "retention live response authority ref")?;
    validate_refs(input.response_policy_refs, "retention live response policy ref")?;
    validate_refs(input.response_resource_refs, "retention live response resource ref")?;
    validate_refs(input.response_transport_evidence_refs, "retention live response evidence ref")?;
    debug_assert!(!input.requester_ref.is_empty());
    debug_assert!(!input.peer_ref.is_empty());
    Ok(())
}

pub(super) fn validate_request_send<Root: ?Sized>(
    input: &super::inputs::RemoteGcClearanceLiveRequestSendInput<'_, Root>,
) -> crate::failures::Result<()> {
    validate_request(&molten_retention_core::peer::ask::RemoteGcClearanceRequestInput {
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
    })?;
    validate_route(RouteSpec {
        requester_node_id: input.requester_node_id,
        peer_node_id: input.peer_node_id,
        topic: input.topic,
    })?;
    validate_refs(input.peer_bootstrap_refs, "retention live peer bootstrap ref")?;
    validate_refs(input.authority_refs, "retention live authority ref")?;
    validate_refs(input.policy_refs, "retention live policy ref")?;
    validate_refs(input.resource_refs, "retention live resource ref")?;
    validate_refs(input.transport_evidence_refs, "retention live transport evidence ref")?;
    debug_assert!(!input.requester_node_id.is_empty());
    debug_assert!(!input.peer_node_id.is_empty());
    Ok(())
}

pub(super) fn validate_response_send<Root: ?Sized>(
    input: &super::inputs::RemoteGcClearanceLiveResponseSendInput<'_, Root>,
    request_value: &molten_preserves_core::model::PackedValue,
) -> crate::failures::Result<()> {
    molten_retention_core::peer::ask::parse_remote_gc_clearance_request(request_value)?;
    validate_refs(input.response_evidence_refs, "retention live response evidence ref")?;
    validate_refs(input.retained_refs, "retention live retained ref")?;
    validate_refs(input.revoked_refs, "retention live revoked ref")?;
    molten_retention_core::guard::ensure_diagnostic_count(
        input.response_diagnostics,
        "retention live response diagnostics",
    )?;
    validate_name(input.peer_node_id, molten_preserves_core::view::FieldLabel("retention live peer node id"))?;
    validate_name(
        input.requester_node_id,
        molten_preserves_core::view::FieldLabel("retention live requester node id"),
    )?;
    validate_name(input.topic, molten_preserves_core::view::FieldLabel("retention live topic"))?;
    validate_refs(input.peer_bootstrap_refs, "retention live response peer bootstrap ref")?;
    validate_refs(input.authority_refs, "retention live response authority ref")?;
    validate_refs(input.policy_refs, "retention live response policy ref")?;
    validate_refs(input.resource_refs, "retention live response resource ref")?;
    validate_refs(input.transport_evidence_refs, "retention live response transport evidence ref")?;
    debug_assert!(!input.peer_node_id.is_empty());
    debug_assert!(!input.topic.is_empty());
    Ok(())
}

pub(super) fn validate_import<Root: ?Sized>(
    input: &super::inputs::RemoteGcClearanceLiveImportWorkflowInput<'_, Root>,
) -> crate::failures::Result<()> {
    molten_retention_core::guard::require_ref(
        input.request_ingress_ref,
        molten_preserves_core::view::FieldLabel("retention live request ingress ref"),
    )?;
    molten_retention_core::guard::require_ref(
        input.response_ingress_ref,
        molten_preserves_core::view::FieldLabel("retention live response ingress ref"),
    )?;
    molten_retention_core::guard::require_optional_ref(input.expected_peer_ref, "retention live expected peer ref")?;
    molten_retention_core::guard::require_optional_ref(
        input.expected_remote_ref,
        "retention live expected remote ref",
    )?;
    Ok(())
}
