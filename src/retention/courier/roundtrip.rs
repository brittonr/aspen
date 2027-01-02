//! The two-node Iroh loopback of a remote-clearance request and response.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

type LoopbackInput<'a> = super::inputs::RemoteGcClearanceLiveLoopbackInput<'a>;
const DIAGNOSTICS: &str = "retention live workflow diagnostics";

pub async fn run_remote_gc_clearance_live_loopback(
    input: LoopbackInput<'_>,
) -> crate::failures::Result<super::inputs::RemoteGcClearanceLiveLoopback> {
    let retention_root = super::super::stockroom::open_capability_retention_root(input.root)?;
    super::super::stockroom::ensure_store(&retention_root)?;
    super::admit::validate_loopback(&input)?;
    let request = store_request(&retention_root, &input)?;
    let request_leg =
        deliver(&input, Leg::Request, &request.request_ref, None, std::slice::from_ref(&request.request_ref)).await?;
    let response = store_response(&retention_root, &input, &request)?;
    let response_leg = deliver(&input, Leg::Response, &response.response_ref, Some(&request.request_ref), &[
        request.request_ref.clone(),
        response.response_ref.clone(),
    ])
    .await?;
    let import = super::super::entry::clearing::import_remote_gc_clearance_response_with_root(
        super::super::entry::clearing::RemoteGcClearanceImportInput {
            root: &retention_root,
            request_value: &request.value,
            response_value: &response.value,
            expected_peer_ref: Some(input.peer_ref),
            expected_remote_ref: Some(input.remote_ref),
        },
    )?;
    let workflow = store_workflow(&retention_root, [&request.value, &response.value, &import.value], [
        &request_leg,
        &response_leg,
    ])?;
    debug_assert!(!request.request_ref.is_empty());
    debug_assert!(!response.response_ref.is_empty());
    Ok(super::inputs::RemoteGcClearanceLiveLoopback {
        request,
        response,
        import,
        workflow,
        request_publish_receipt_value: request_leg.live.publish_receipt_value,
        request_receive_receipt_value: request_leg.live.receive_receipt_value,
        response_publish_receipt_value: response_leg.live.publish_receipt_value,
        response_receive_receipt_value: response_leg.live.receive_receipt_value,
    })
}

/// The control request of one leg and what its Iroh loopback recorded.
struct LiveLeg {
    control_ref: String,
    live: crate::daemon_core::ControlLiveLoopback,
}

/// Builds the control request of one leg over its transport evidence and runs it over Iroh.
async fn deliver(
    input: &LoopbackInput<'_>,
    direction: Leg,
    target_ref: &str,
    payload_ref: Option<&str>,
    extra_refs: &[String],
) -> crate::failures::Result<LiveLeg> {
    let (transport_refs, label) = match direction {
        Leg::Request => (input.request_transport_evidence_refs, "retention live request transport evidence ref"),
        Leg::Response => (input.response_transport_evidence_refs, "retention live response transport evidence ref"),
    };
    let evidence_refs = molten_retention_core::guard::refs_with_extra(transport_refs, extra_refs, label)?;
    let (control_ref, control_value) = control(input, direction, target_ref, payload_ref, &evidence_refs)?;
    let live = leg(input, direction, &control_value, &evidence_refs).await?;
    Ok(LiveLeg { control_ref, live })
}

fn store_response(
    root: &super::super::CapabilityRetentionRoot,
    input: &LoopbackInput<'_>,
    request: &molten_retention_core::peer::ask::RemoteGcClearanceRequest,
) -> crate::failures::Result<molten_retention_core::peer::answer::RemoteGcClearanceResponse> {
    super::super::entry::clearing::store_remote_gc_clearance_response_with_root(
        super::super::entry::clearing::RemoteGcClearanceResponseInput {
            root,
            request_value: &request.value,
            evidence_refs: input.response_evidence_refs,
            retained_refs: input.retained_refs,
            is_current: input.is_current,
            revoked_refs: input.revoked_refs,
            diagnostics: input.response_diagnostics,
        },
    )
}

/// Builds and stores the live workflow from the request, response, and import values and both legs.
fn store_workflow(
    root: &super::super::CapabilityRetentionRoot,
    [request_value, response_value, import_value]: [&molten_preserves_core::model::PackedValue; 3],
    [request_leg, response_leg]: [&LiveLeg; 2],
) -> crate::failures::Result<molten_retention_core::peer::relay::RemoteGcClearanceLiveWorkflow> {
    let transport_diagnostics = transport_notes(&request_leg.live, &response_leg.live)?;
    let workflow_value = molten_retention_core::peer::relay::remote_gc_clearance_live_workflow_value(
        &molten_retention_core::peer::relay::RemoteGcClearanceLiveWorkflowValueInput {
            request_value,
            response_value,
            import_value,
            request_control_ref: &request_leg.control_ref,
            request_publish_ref: &request_leg.live.publish_receipt_ref,
            request_receive_ref: &request_leg.live.receive_receipt_ref,
            request_ingress_ref: &request_leg.live.ingress_receipt_ref,
            response_control_ref: &response_leg.control_ref,
            response_publish_ref: &response_leg.live.publish_receipt_ref,
            response_receive_ref: &response_leg.live.receive_receipt_ref,
            response_ingress_ref: &response_leg.live.ingress_receipt_ref,
            transport_diagnostics: &transport_diagnostics,
        },
    )?;
    debug_assert!(!request_leg.control_ref.is_empty());
    debug_assert!(!response_leg.control_ref.is_empty());
    super::super::entry::clearing::store_remote_gc_clearance_live_workflow_with_root(root, &workflow_value)
}

fn store_request(
    root: &super::super::CapabilityRetentionRoot,
    input: &LoopbackInput<'_>,
) -> crate::failures::Result<molten_retention_core::peer::ask::RemoteGcClearanceRequest> {
    super::super::entry::clearing::store_remote_gc_clearance_request_with_root(
        root,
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
    )
}

/// Which direction of the loopback a step carries.
#[derive(Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
enum Leg {
    Request,
    Response,
}

/// The authority, policy, and resource refs of one leg.
fn scope<'a>(input: &LoopbackInput<'a>, direction: Leg) -> [&'a [String]; 4] {
    match direction {
        Leg::Request => [
            input.request_peer_bootstrap_refs,
            input.request_authority_refs,
            input.request_policy_refs,
            input.request_resource_refs,
        ],
        Leg::Response => [
            input.response_peer_bootstrap_refs,
            input.response_authority_refs,
            input.response_policy_refs,
            input.response_resource_refs,
        ],
    }
}

fn control(
    input: &LoopbackInput<'_>,
    direction: Leg,
    target_ref: &str,
    payload_ref: Option<&str>,
    evidence_refs: &[String],
) -> crate::failures::Result<(String, preserves::IOValue)> {
    let [_, authority_refs, policy_refs, resource_refs] = scope(input, direction);
    super::evidence::control_request_value(&super::evidence::ControlRequestInput {
        target_ref,
        payload_ref,
        authority_refs,
        policy_refs,
        resource_refs,
        evidence_refs,
    })
}

async fn leg(
    input: &LoopbackInput<'_>,
    direction: Leg,
    control_value: &preserves::IOValue,
    evidence_refs: &[String],
) -> crate::failures::Result<crate::daemon_core::ControlLiveLoopback> {
    let [peer_bootstrap_refs, authority_refs, policy_refs, resource_refs] = scope(input, direction);
    let (state_root, from_peer, to_node, sequence) = match direction {
        Leg::Request => (input.peer_node_root, input.requester_node_id, input.peer_node_id, input.request_sequence),
        Leg::Response => {
            (input.requester_node_root, input.peer_node_id, input.requester_node_id, input.response_sequence)
        }
    };
    debug_assert!(!from_peer.is_empty());
    debug_assert!(!to_node.is_empty());
    crate::daemon_core::control_live_iroh_loopback(&crate::daemon_core::ControlLiveLoopbackInput {
        state_root,
        request_value: control_value,
        from_peer,
        to_node,
        topic: input.topic,
        sequence,
        peer_bootstrap_refs,
        authority_refs,
        policy_refs,
        resource_refs,
        evidence_refs,
    })
    .await
}

fn transport_notes(
    request_live: &crate::daemon_core::ControlLiveLoopback,
    response_live: &crate::daemon_core::ControlLiveLoopback,
) -> crate::failures::Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    let receipts = [
        ("request-publish", &request_live.publish_receipt_value),
        ("request-receive", &request_live.receive_receipt_value),
        ("response-publish", &response_live.publish_receipt_value),
        ("response-receive", &response_live.receive_receipt_value),
    ];
    for (phase, value) in receipts {
        let notes = super::evidence::transport_diagnostics(phase, value)?;
        molten_retention_core::guard::extend_bounded(
            &mut diagnostics,
            notes,
            molten_retention_core::vocab::MAX_DIAGNOSTICS,
            DIAGNOSTICS,
        )?;
    }
    Ok(diagnostics)
}
