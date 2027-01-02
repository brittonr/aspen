//! Session operations: start a role's session, then send, receive, choose, or offer along its
//! projected actions. Each operation decides before any shell effect and emits a canonical
//! operation receipt; a passing one also emits the next session state.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod fixture;
mod moves;
mod records;

pub use fixture::*;
pub use moves::*;
pub use records::*;

use super::wire::*;

type Value = molten_preserves_core::model::PackedValue;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;
type ExchangeMessage = super::kinds::ExchangeMessage;
type OperationRun = super::kinds::OperationRun;
type DialogState = super::kinds::DialogState;
type TransitionInput<'a> = super::kinds::EndpointTransitionInput<'a>;

const PROTOCOL_MESSAGE_SCHEMA: &str = molten_preserves_core::schema::PROTOCOL_MESSAGE_SCHEMA;

/// Parameters for [`start_dialog`].
#[derive(Clone, Debug)]
pub struct StartDialogInput<'a> {
    pub role: &'a str,
    pub session_id: &'a str,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
}

/// The initial state of `input.role` in a session of a passing install.
pub fn start_dialog(install: &super::kinds::InstallReceipt, input: StartDialogInput<'_>) -> Result<DialogState> {
    if install.decision != "pass" {
        return Err(KernelError::artifact("cannot start session from denied protocol install"));
    }
    crate::rules::validate_conversation_id(input.session_id)?;
    crate::rules::validate_refs(&input.authority_refs, "protocol session authority ref")?;
    crate::rules::validate_refs(&input.resource_refs, "protocol session resource ref")?;
    let endpoint = endpoint_for_role(&install.endpoints, input.role)?;
    debug_assert_eq!(install.decision, "pass");
    debug_assert_eq!(endpoint.role, input.role);
    let local_value = super::admit::local_state_value(&endpoint.local_state)?;
    let state_value = super::admit::dialog_state_value(&super::kinds::DialogStateInput {
        protocol_ref: install.manifest.manifest_ref.clone(),
        session_id: input.session_id.to_string(),
        role: input.role.to_string(),
        sequence: 0,
        endpoint: endpoint.value.clone(),
        local_state: local_value,
        seen_message_refs: Vec::new(),
        authority_refs: input.authority_refs,
        resource_refs: input.resource_refs,
    })?;
    super::admit::parse_dialog_state(&state_value)
}

pub fn exchange_message_value(input: &super::kinds::ExchangeMessageInput) -> Result<Value> {
    crate::rules::require_ref(
        &input.protocol_ref,
        molten_preserves_core::view::FieldLabel("protocol message protocol ref"),
    )?;
    crate::rules::validate_conversation_id(&input.session_id)?;
    crate::rules::validate_name(
        &input.from_role,
        molten_preserves_core::view::FieldLabel("protocol message from role"),
    )?;
    crate::rules::validate_name(&input.to_role, molten_preserves_core::view::FieldLabel("protocol message to role"))?;
    crate::rules::validate_name(&input.label, molten_preserves_core::view::FieldLabel("protocol message label"))?;
    crate::rules::validate_name(
        &input.payload_tag,
        molten_preserves_core::view::FieldLabel("protocol message payload tag"),
    )?;
    crate::rules::validate_refs(&input.evidence_refs, "protocol message evidence ref")?;
    debug_assert!(!input.protocol_ref.is_empty());
    debug_assert!(!input.session_id.is_empty());
    Ok(record("protocol-message-v1", vec![
        string(PROTOCOL_MESSAGE_SCHEMA),
        record("protocol", vec![string(&input.protocol_ref)]),
        record("session", vec![string(&input.session_id)]),
        record("from-role", vec![string(&input.from_role)]),
        record("to-role", vec![string(&input.to_role)]),
        record("label", vec![string(&input.label)]),
        record("payload-tag", vec![string(&input.payload_tag)]),
        record("body-or-ref", vec![input.body_or_ref.clone()]),
        record("sequence", vec![u64_value(input.sequence)]),
        record("evidence", vec![refs_sequence(&input.evidence_refs)]),
        checks_value(&["projected-action", "payload-schema-tag", "transport-neutral-payload"]),
    ]))
}

pub fn parse_exchange_message(value: &Value) -> Result<ExchangeMessage> {
    let fields = simple_record(
        value,
        molten_preserves_core::view::FieldLabel("protocol-message-v1"),
        11,
        "expected <protocol-message-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        PROTOCOL_MESSAGE_SCHEMA,
        molten_preserves_core::view::FieldLabel("protocol message schema"),
    )?;
    let checks = parse_checks(&fields[10])?;
    require_check(&checks, "projected-action", molten_preserves_core::view::FieldLabel("protocol message"))?;
    let protocol_ref = record_ref(&fields[1], "protocol")?;
    let session_id = record_string(&fields[2], "session")?;
    crate::rules::validate_conversation_id(&session_id)?;
    debug_assert_eq!(fields.len(), 11);
    debug_assert!(!session_id.is_empty());
    Ok(ExchangeMessage {
        message_ref: canonical_hash(value),
        protocol_ref,
        session_id,
        from_role: record_string(&fields[3], "from-role")?,
        to_role: record_string(&fields[4], "to-role")?,
        label: record_string(&fields[5], "label")?,
        payload_tag: record_string(&fields[6], "payload-tag")?,
        body_or_ref: record_value(&fields[7], "body-or-ref")?,
        sequence: record_u64(&fields[8], "sequence")?,
        evidence_refs: parse_ref_sequence(&fields[9], "evidence")?,
        value: value.clone(),
    })
}

/// Sends along the first projected action, binding the authority and resource refs after the
/// caller's evidence in the message.
// r[impl molten.fabric_transport.no_std_protocol_session_kernel]
pub fn send_exchange_message(input: super::kinds::SendStepInput) -> Result<OperationRun> {
    let state = super::admit::parse_dialog_state(&input.state)?;
    let gates = OperationGates::new(&input.authority_refs, &input.resource_refs, &[]);
    let diagnostics = admission_diagnostics(&input.authority_refs, &input.resource_refs)?;
    if !diagnostics.is_empty() {
        return deny_operation("send", &state, None, gates, diagnostics);
    }
    let preflight = evaluate_endpoint_transition(TransitionInput {
        operation: "send",
        prior: &state,
        peer: Some(&input.to_role),
        label: &input.label,
        payload_tag: Some(&input.payload_tag),
        message: None,
        next: None,
    })?;
    if preflight.decision != "pass" {
        return deny_operation("send", &state, None, gates, preflight.diagnostics);
    }
    let mut evidence_refs = Vec::with_capacity(
        input
            .evidence_refs
            .len()
            .saturating_add(input.authority_refs.len())
            .saturating_add(input.resource_refs.len()),
    );
    evidence_refs.extend(input.evidence_refs.iter().cloned());
    evidence_refs.extend(input.authority_refs.iter().cloned());
    evidence_refs.extend(input.resource_refs.iter().cloned());
    let message_value = exchange_message_value(&super::kinds::ExchangeMessageInput {
        protocol_ref: state.protocol_ref.clone(),
        session_id: state.session_id.clone(),
        from_role: state.role.clone(),
        to_role: input.to_role,
        label: input.label,
        payload_tag: input.payload_tag,
        body_or_ref: input.body_or_ref,
        sequence: state.sequence,
        evidence_refs,
    })?;
    let message = parse_exchange_message(&message_value)?;
    let transition = evaluate_endpoint_transition(TransitionInput {
        operation: "send",
        prior: &state,
        peer: Some(&message.to_role),
        label: &message.label,
        payload_tag: Some(&message.payload_tag),
        message: Some(&message),
        next: None,
    })?;
    if transition.decision != "pass" {
        return deny_operation("send", &state, Some(&message), gates, transition.diagnostics);
    }
    let next_state = advance_from(&state, transition, "send transition missing next local state")?;
    debug_assert_eq!(next_state.sequence, state.sequence.saturating_add(1));
    debug_assert_eq!(next_state.role, state.role);
    pass_operation("send", &state, Some(&message), &next_state, gates)
}

pub fn receive_exchange_message(input: super::kinds::ReceiveStepInput) -> Result<OperationRun> {
    let state = super::admit::parse_dialog_state(&input.state)?;
    let message = parse_exchange_message(&input.message)?;
    let gates = OperationGates::new(&input.authority_refs, &input.resource_refs, &input.carrier_refs);
    let diagnostics = admission_diagnostics(&input.authority_refs, &input.resource_refs)?;
    if !diagnostics.is_empty() {
        return deny_operation("receive", &state, Some(&message), gates, diagnostics);
    }
    let transition = evaluate_endpoint_transition(TransitionInput {
        operation: "receive",
        prior: &state,
        peer: Some(&message.from_role),
        label: &message.label,
        payload_tag: Some(&message.payload_tag),
        message: Some(&message),
        next: None,
    })?;
    if transition.decision != "pass" {
        return deny_operation("receive", &state, Some(&message), gates, transition.diagnostics);
    }
    let next_state = advance_from(&state, transition, "receive transition missing next local state")?;
    debug_assert_eq!(next_state.sequence, state.sequence.saturating_add(1));
    debug_assert_eq!(next_state.role, state.role);
    pass_operation("receive", &state, Some(&message), &next_state, gates)
}

pub fn choose_branch(input: super::kinds::BranchOperationInput) -> Result<OperationRun> {
    branch_operation(
        molten_preserves_core::view::FieldLabel("branch"),
        input,
        "branch transition missing next local state",
    )
}

pub fn offer_branch(input: super::kinds::BranchOperationInput) -> Result<OperationRun> {
    branch_operation(
        molten_preserves_core::view::FieldLabel("offer"),
        input,
        "offer transition missing next local state",
    )
}

fn branch_operation(
    operation: molten_preserves_core::view::FieldLabel<'_>,
    input: super::kinds::BranchOperationInput,
    missing_next: &str,
) -> Result<OperationRun> {
    let operation = operation.as_str();
    let state = super::admit::parse_dialog_state(&input.state)?;
    let gates = OperationGates::new(&input.authority_refs, &input.resource_refs, &input.carrier_refs);
    let diagnostics = admission_diagnostics(&input.authority_refs, &input.resource_refs)?;
    if !diagnostics.is_empty() {
        return deny_operation(operation, &state, None, gates, diagnostics);
    }
    let transition = evaluate_endpoint_transition(TransitionInput {
        operation,
        prior: &state,
        peer: None,
        label: &input.label,
        payload_tag: None,
        message: None,
        next: None,
    })?;
    if transition.decision != "pass" {
        return deny_operation(operation, &state, None, gates, transition.diagnostics);
    }
    let next_state = advance_from(&state, transition, missing_next)?;
    debug_assert_eq!(next_state.sequence, state.sequence.saturating_add(1));
    debug_assert_eq!(next_state.role, state.role);
    pass_operation(operation, &state, None, &next_state, gates)
}

fn endpoint_for_role(endpoints: &[super::kinds::RoleProjection], role: &str) -> Result<super::kinds::RoleProjection> {
    endpoints
        .iter()
        .find(|endpoint| endpoint.role == role)
        .cloned()
        .ok_or_else(|| KernelError::artifact(format!("missing endpoint for role {role}")))
}
