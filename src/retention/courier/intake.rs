//! Imports a live remote-clearance exchange from its explicit send and receive evidence.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

type ImportInput<'a> = super::inputs::RemoteGcClearanceLiveImportWorkflowInput<'a>;
const DIAGNOSTICS: &str = "retention live workflow diagnostics";

/// The parsed control-plane evidence of one direction.
struct Direction {
    control: crate::kernel::ControlRequest,
    control_ref: String,
    send: crate::daemon_core::ControlLiveSendReceipt,
    receive: super::evidence::NodeLiveTransportReceipt,
}

pub fn import_remote_gc_clearance_live_workflow(
    input: ImportInput<'_>,
) -> crate::failures::Result<super::inputs::RemoteGcClearanceLiveImportWorkflow> {
    let retention_root = super::super::stockroom::open_capability_retention_root(input.root)?;
    super::super::stockroom::ensure_store(&retention_root)?;
    super::admit::validate_import(&input)?;
    let request_value = input.request_value.packed()?;
    let response_value = input.response_value.packed()?;
    let request = molten_retention_core::peer::ask::parse_remote_gc_clearance_request(&request_value)?;
    let response_ref = molten_preserves_core::build::canonical_hash(&response_value);
    let import = super::super::entry::clearing::import_remote_gc_clearance_response_with_root(
        super::super::entry::clearing::RemoteGcClearanceImportInput {
            root: &retention_root,
            request_value: &request_value,
            response_value: &response_value,
            expected_peer_ref: input.expected_peer_ref,
            expected_remote_ref: input.expected_remote_ref,
        },
    )?;
    let (outbound, inbound) = directions(&input)?;
    let diagnostics = live_diagnostics(
        &input,
        ExchangeRefs {
            request_ref: &request.request_ref,
            response_ref: &response_ref,
        },
        [&outbound, &inbound],
    )?;
    let workflow_value = molten_retention_core::peer::relay::remote_gc_clearance_live_workflow_value(
        &molten_retention_core::peer::relay::RemoteGcClearanceLiveWorkflowValueInput {
            request_value: &request_value,
            response_value: &response_value,
            import_value: &import.value,
            request_control_ref: &outbound.control_ref,
            request_publish_ref: &super::evidence::publish_ref(&outbound.send),
            request_receive_ref: &outbound.receive.receipt_ref,
            request_ingress_ref: input.request_ingress_ref,
            response_control_ref: &inbound.control_ref,
            response_publish_ref: &super::evidence::publish_ref(&inbound.send),
            response_receive_ref: &inbound.receive.receipt_ref,
            response_ingress_ref: input.response_ingress_ref,
            transport_diagnostics: &diagnostics,
        },
    )?;
    let workflow = super::super::entry::clearing::store_remote_gc_clearance_live_workflow_with_root(
        &retention_root,
        &workflow_value,
    )?;
    debug_assert!(!outbound.send.receipt_ref.is_empty());
    debug_assert!(!inbound.send.receipt_ref.is_empty());
    Ok(super::inputs::RemoteGcClearanceLiveImportWorkflow {
        import,
        workflow,
        request_send_receipt_ref: outbound.send.receipt_ref,
        response_send_receipt_ref: inbound.send.receipt_ref,
    })
}

/// Parses both directions in the order the evidence was always read: both controls, both control
/// refs, both send receipts, then both receive receipts.
fn directions(input: &ImportInput<'_>) -> crate::failures::Result<(Direction, Direction)> {
    let request_control = crate::kernel::parse_control_request(input.request_control_value)?;
    let response_control = crate::kernel::parse_control_request(input.response_control_value)?;
    let request_control_ref = crate::codec::canonical_hash(input.request_control_value)?;
    let response_control_ref = crate::codec::canonical_hash(input.response_control_value)?;
    let request_send = crate::daemon_core::parse_control_live_send_receipt(input.request_send_receipt_value)?;
    let response_send = crate::daemon_core::parse_control_live_send_receipt(input.response_send_receipt_value)?;
    let request_receive = super::evidence::parse_receipt(input.request_receive_receipt_value)?;
    let response_receive = super::evidence::parse_receipt(input.response_receive_receipt_value)?;
    debug_assert!(!request_control_ref.is_empty());
    debug_assert!(!response_control_ref.is_empty());
    Ok((
        Direction {
            control: request_control,
            control_ref: request_control_ref,
            send: request_send,
            receive: request_receive,
        },
        Direction {
            control: response_control,
            control_ref: response_control_ref,
            send: response_send,
            receive: response_receive,
        },
    ))
}

struct ExchangeRefs<'a> {
    request_ref: &'a str,
    response_ref: &'a str,
}

fn live_diagnostics(
    input: &ImportInput<'_>,
    refs: ExchangeRefs<'_>,
    [outbound, inbound]: [&Direction; 2],
) -> crate::failures::Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    let phases = [
        ("request", outbound, refs.request_ref, None, input.request_ingress_ref),
        ("response", inbound, refs.response_ref, Some(refs.request_ref), input.response_ingress_ref),
    ];
    for (phase, evidence, target_ref, payload_ref, ingress_ref) in phases {
        let control_phase = format!("{phase}-control");
        let notes = super::evidence::control_diagnostics(
            super::evidence::DiagnosticPhase(&control_phase),
            &evidence.control,
            target_ref,
            payload_ref,
        );
        push_all(&mut diagnostics, notes)?;
        push_all(&mut diagnostics, super::evidence::send_diagnostics(&format!("{phase}-send"), &evidence.send))?;
        let receive_phase = format!("{phase}-receive");
        push_all(&mut diagnostics, super::evidence::received_diagnostics(&receive_phase, &evidence.receive)?)?;
        let binding = super::evidence::receive_binding_diagnostics(
            super::evidence::DiagnosticPhase(&receive_phase),
            &evidence.send,
            &evidence.receive,
            ingress_ref,
        );
        push_all(&mut diagnostics, binding)?;
    }
    debug_assert!(u64::try_from(diagnostics.len()).is_ok_and(|n| n <= molten_retention_core::vocab::MAX_DIAGNOSTICS));
    debug_assert!(!refs.request_ref.is_empty());
    Ok(diagnostics)
}

fn push_all(diagnostics: &mut impl crate::bounded::VecSink<String>, notes: Vec<String>) -> crate::failures::Result<()> {
    Ok(molten_retention_core::guard::extend_bounded(
        diagnostics,
        notes,
        molten_retention_core::vocab::MAX_DIAGNOSTICS,
        DIAGNOSTICS,
    )?)
}
