//! Live workflow protocol gate: role pairs and the session message run.
//!
//! The session runs on kernel values; the gate artifact keeps the daemon's `IOValue` form.

type Packed = molten_preserves_core::model::PackedValue;

pub fn gate_control_live_workflow_protocol(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowProtocolGateInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::artifacts::ControlLiveWorkflowProtocolGate> {
    super::super::wire::transcript::validate_live_workflow_protocol_gate_input(input)?;
    let (evidence, diagnostics) = super::super::wire::transcript::live_workflow_protocol_evidence(input)?;
    let manifest_value = super::super::wire::transcript::live_workflow_protocol_manifest_value()?;
    let install = crate::conversation::install_protocol_manifest_value(&manifest_value)?;
    let authority_refs = vec![evidence.authority_ref.clone()];
    let resource_refs = vec![evidence.resource_ref.clone()];
    let values = run_values(input, &install, &evidence, &authority_refs, &resource_refs)?;
    let gate = crate::conversation::gate_protocol_session_lifecycle_with_diagnostics(
        crate::conversation::LifecycleGateInput {
            install_receipt: install.value.clone(),
            initial_states: values.initial_state_values.clone(),
            operation_receipts: values.operation_receipt_values.clone(),
            messages: values.message_values.clone(),
            next_states: values.next_state_values.clone(),
        },
        diagnostics,
    )?;
    debug_assert!(!evidence.session_id.is_empty());
    debug_assert!(!gate.receipt_ref.is_empty());
    Ok(super::super::vocabulary::artifacts::ControlLiveWorkflowProtocolGate {
        session_id: evidence.session_id,
        install_receipt_ref: gate.install_ref.clone(),
        protocol_ref: gate.protocol_ref.clone(),
        receipt_ref: gate.receipt_ref.clone(),
        receipt_value: crate::codec::iovalue_from_packed(&gate.value)?,
        decision: gate.decision,
        operation_count: gate.operation_count,
        message_count: gate.message_count,
        diagnostics: gate.diagnostics,
        manifest_value: crate::codec::iovalue_from_packed(&manifest_value)?,
        install_receipt_value: crate::codec::iovalue_from_packed(&install.value)?,
        initial_state_values: iovalues(&values.initial_state_values)?,
        operation_receipt_values: iovalues(&values.operation_receipt_values)?,
        message_values: iovalues(&values.message_values)?,
        next_state_values: iovalues(&values.next_state_values)?,
    })
}

fn iovalues(values: &[Packed]) -> crate::failures::Result<Vec<preserves::IOValue>> {
    values.iter().map(crate::codec::iovalue_from_packed).collect()
}

struct RolePair {
    sender: crate::conversation::DialogState,
    receiver: crate::conversation::DialogState,
}

struct LegInput<'a> {
    origin_state: &'a Packed,
    target_state: &'a Packed,
    target_role: &'a str,
    label: &'a str,
    payload_tag: &'a str,
    body_or_ref: Packed,
    authority_refs: &'a [String],
    resource_refs: &'a [String],
    evidence_refs: Vec<String>,
    carrier_refs: Vec<String>,
    message_label: &'a str,
    origin_label: &'a str,
    target_label: &'a str,
}

struct LegOutput {
    send: crate::conversation::OperationRun,
    receive: crate::conversation::OperationRun,
    message: crate::conversation::ExchangeMessage,
    origin_next: crate::conversation::DialogState,
    target_next: crate::conversation::DialogState,
}

struct RunValues {
    initial_state_values: Vec<Packed>,
    operation_receipt_values: Vec<Packed>,
    message_values: Vec<Packed>,
    next_state_values: Vec<Packed>,
}

fn start_pair(
    install: &crate::conversation::InstallReceipt,
    session_id: &str,
    authority_refs: &[String],
    resource_refs: &[String],
) -> crate::failures::Result<RolePair> {
    Ok(RolePair {
        sender: crate::conversation::start_protocol_session(install, crate::conversation::StartDialogInput {
            role: "sender",
            session_id,
            authority_refs: authority_refs.to_vec(),
            resource_refs: resource_refs.to_vec(),
        })?,
        receiver: crate::conversation::start_protocol_session(install, crate::conversation::StartDialogInput {
            role: "receiver",
            session_id,
            authority_refs: authority_refs.to_vec(),
            resource_refs: resource_refs.to_vec(),
        })?,
    })
}

fn step_leg(input: LegInput<'_>) -> crate::failures::Result<LegOutput> {
    let authority_refs = input.authority_refs.to_vec();
    let resource_refs = input.resource_refs.to_vec();
    let send = crate::conversation::send_protocol_message(crate::conversation::SendStepInput {
        state: input.origin_state.clone(),
        to_role: input.target_role.to_string(),
        label: input.label.to_string(),
        payload_tag: input.payload_tag.to_string(),
        body_or_ref: input.body_or_ref,
        authority_refs: authority_refs.clone(),
        resource_refs: resource_refs.clone(),
        evidence_refs: input.evidence_refs,
    })?;
    let message = protocol_message(&send, input.message_label)?;
    let receive = crate::conversation::receive_protocol_message(crate::conversation::ReceiveStepInput {
        state: input.target_state.clone(),
        message: message.value.clone(),
        authority_refs,
        resource_refs,
        carrier_refs: input.carrier_refs,
    })?;
    debug_assert!(!input.target_role.is_empty());
    debug_assert!(!input.label.is_empty());
    Ok(LegOutput {
        origin_next: protocol_next_state(&send, input.origin_label)?,
        target_next: protocol_next_state(&receive, input.target_label)?,
        send,
        receive,
        message,
    })
}

fn run_values(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowProtocolGateInput<'_>,
    install: &crate::conversation::InstallReceipt,
    evidence: &super::super::wire::transcript::LiveWorkflowProtocolEvidence,
    authority_refs: &[String],
    resource_refs: &[String],
) -> crate::failures::Result<RunValues> {
    let initial = start_pair(install, &evidence.session_id, authority_refs, resource_refs)?;
    let handoff = step_leg(LegInput {
        origin_state: &initial.sender.value,
        target_state: &initial.receiver.value,
        target_role: "receiver",
        label: "bundle-handoff",
        payload_tag: "workflow-bundle",
        body_or_ref: crate::codec::packed_from_iovalue(input.bundle_value)?,
        authority_refs,
        resource_refs,
        evidence_refs: vec![evidence.gate_receipt_ref.clone()],
        carrier_refs: vec![evidence.gate_receipt_ref.clone()],
        message_label: "bundle handoff",
        origin_label: "bundle handoff sender",
        target_label: "bundle handoff receiver",
    })?;
    let apply = step_leg(LegInput {
        origin_state: &handoff.origin_next.value,
        target_state: &handoff.target_next.value,
        target_role: "receiver",
        label: "apply-evidence",
        payload_tag: "apply-receipt",
        body_or_ref: crate::codec::packed_from_iovalue(input.apply_receipt_value)?,
        authority_refs,
        resource_refs,
        evidence_refs: vec![evidence.apply_receipt_ref.clone(), evidence.gate_receipt_ref.clone()],
        carrier_refs: vec![evidence.apply_receipt_ref.clone()],
        message_label: "apply evidence",
        origin_label: "apply evidence sender",
        target_label: "apply evidence receiver",
    })?;
    let ack = step_leg(LegInput {
        origin_state: &apply.target_next.value,
        target_state: &apply.origin_next.value,
        target_role: "sender",
        label: "ack-evidence",
        payload_tag: "workflow-ack",
        body_or_ref: crate::codec::packed_from_iovalue(input.ack_value)?,
        authority_refs,
        resource_refs,
        evidence_refs: vec![evidence.reconcile_receipt_ref.clone(), evidence.ack_ref.clone()],
        carrier_refs: vec![evidence.ack_ref.clone()],
        message_label: "workflow ack",
        origin_label: "workflow ack receiver",
        target_label: "workflow ack sender",
    })?;
    debug_assert!(!evidence.session_id.is_empty());
    debug_assert!(!authority_refs.is_empty());
    Ok(pack_run_values(initial, handoff, apply, ack))
}

fn pack_run_values(initial: RolePair, handoff: LegOutput, apply: LegOutput, ack: LegOutput) -> RunValues {
    RunValues {
        initial_state_values: vec![initial.sender.value, initial.receiver.value],
        operation_receipt_values: vec![
            handoff.send.receipt.value,
            handoff.receive.receipt.value,
            apply.send.receipt.value,
            apply.receive.receipt.value,
            ack.send.receipt.value,
            ack.receive.receipt.value,
        ],
        message_values: vec![handoff.message.value, apply.message.value, ack.message.value],
        next_state_values: vec![
            handoff.origin_next.value,
            handoff.target_next.value,
            apply.origin_next.value,
            apply.target_next.value,
            ack.origin_next.value,
            ack.target_next.value,
        ],
    }
}

fn protocol_message(
    run: &crate::conversation::OperationRun,
    label: &str,
) -> crate::failures::Result<crate::conversation::ExchangeMessage> {
    run.message.clone().ok_or_else(|| {
        crate::failures::Failure::invalid_harness(format!(
            "node control live workflow protocol missing {label} message"
        ))
    })
}

fn protocol_next_state(
    run: &crate::conversation::OperationRun,
    label: &str,
) -> crate::failures::Result<crate::conversation::DialogState> {
    run.next_state.clone().ok_or_else(|| {
        crate::failures::Failure::invalid_harness(format!(
            "node control live workflow protocol missing {label} next state"
        ))
    })
}
