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
type ProtocolError = crate::denial::ProtocolError;
type Result<T, E = ProtocolError> = crate::denial::Result<T, E>;
type ProtocolMessage = super::kinds::ProtocolMessage;
type ProtocolOperationRun = super::kinds::ProtocolOperationRun;
type ProtocolSessionState = super::kinds::ProtocolSessionState;
type TransitionInput<'a> = super::kinds::ProtocolEndpointTransitionInput<'a>;

const PROTOCOL_MESSAGE_SCHEMA: &str = molten_preserves_core::schema::PROTOCOL_MESSAGE_SCHEMA;

/// The initial state of `role` in a session of a passing install.
pub fn start_protocol_session(
    install: &super::kinds::ProtocolInstallReceipt,
    role: &str,
    session_id: &str,
    authority_refs: Vec<String>,
    resource_refs: Vec<String>,
) -> Result<ProtocolSessionState> {
    if install.decision != "pass" {
        return Err(ProtocolError::artifact("cannot start session from denied protocol install"));
    }
    crate::rules::validate_session_id(session_id)?;
    crate::rules::validate_refs(&authority_refs, "protocol session authority ref")?;
    crate::rules::validate_refs(&resource_refs, "protocol session resource ref")?;
    let endpoint = endpoint_for_role(&install.endpoints, role)?;
    let local_value = super::admit::protocol_local_state_value(&endpoint.local_state)?;
    let state_value = super::admit::protocol_session_state_value(&super::kinds::ProtocolSessionStateInput {
        protocol_ref: install.manifest.manifest_ref.clone(),
        session_id: session_id.to_string(),
        role: role.to_string(),
        sequence: 0,
        endpoint: endpoint.value.clone(),
        local_state: local_value,
        seen_message_refs: Vec::new(),
        authority_refs,
        resource_refs,
    })?;
    super::admit::parse_protocol_session_state(&state_value)
}

pub fn protocol_message_value(input: &super::kinds::ProtocolMessageInput) -> Result<Value> {
    crate::rules::require_ref(&input.protocol_ref, "protocol message protocol ref")?;
    crate::rules::validate_session_id(&input.session_id)?;
    crate::rules::validate_name(&input.from_role, "protocol message from role")?;
    crate::rules::validate_name(&input.to_role, "protocol message to role")?;
    crate::rules::validate_name(&input.label, "protocol message label")?;
    crate::rules::validate_name(&input.payload_tag, "protocol message payload tag")?;
    crate::rules::validate_refs(&input.evidence_refs, "protocol message evidence ref")?;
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

pub fn parse_protocol_message(value: &Value) -> Result<ProtocolMessage> {
    let fields = simple_record(value, "protocol-message-v1", 11, "expected <protocol-message-v1 ...>")?;
    require_schema(&fields[0], PROTOCOL_MESSAGE_SCHEMA, "protocol message schema")?;
    let checks = parse_checks(&fields[10])?;
    require_check(&checks, "projected-action", "protocol message")?;
    let protocol_ref = record_ref(&fields[1], "protocol")?;
    let session_id = record_string(&fields[2], "session")?;
    crate::rules::validate_session_id(&session_id)?;
    Ok(ProtocolMessage {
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
pub fn send_protocol_message(input: super::kinds::ProtocolSendInput) -> Result<ProtocolOperationRun> {
    let state = super::admit::parse_protocol_session_state(&input.state)?;
    let gates = OperationGates::new(&input.authority_refs, &input.resource_refs, &[]);
    let diagnostics = admission_diagnostics(&input.authority_refs, &input.resource_refs)?;
    if !diagnostics.is_empty() {
        return deny_operation("send", &state, None, gates, diagnostics);
    }
    let preflight = evaluate_protocol_endpoint_transition(TransitionInput {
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
    let message_value = protocol_message_value(&super::kinds::ProtocolMessageInput {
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
    let message = parse_protocol_message(&message_value)?;
    let transition = evaluate_protocol_endpoint_transition(TransitionInput {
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
    pass_operation("send", &state, Some(&message), &next_state, gates)
}

pub fn receive_protocol_message(input: super::kinds::ProtocolReceiveInput) -> Result<ProtocolOperationRun> {
    let state = super::admit::parse_protocol_session_state(&input.state)?;
    let message = parse_protocol_message(&input.message)?;
    let gates = OperationGates::new(&input.authority_refs, &input.resource_refs, &input.carrier_refs);
    let diagnostics = admission_diagnostics(&input.authority_refs, &input.resource_refs)?;
    if !diagnostics.is_empty() {
        return deny_operation("receive", &state, Some(&message), gates, diagnostics);
    }
    let transition = evaluate_protocol_endpoint_transition(TransitionInput {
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
    pass_operation("receive", &state, Some(&message), &next_state, gates)
}

pub fn choose_protocol_branch(input: super::kinds::ProtocolBranchOperationInput) -> Result<ProtocolOperationRun> {
    branch_operation("branch", input, "branch transition missing next local state")
}

pub fn offer_protocol_branch(input: super::kinds::ProtocolBranchOperationInput) -> Result<ProtocolOperationRun> {
    branch_operation("offer", input, "offer transition missing next local state")
}

fn branch_operation(
    operation: &str,
    input: super::kinds::ProtocolBranchOperationInput,
    missing_next: &str,
) -> Result<ProtocolOperationRun> {
    let state = super::admit::parse_protocol_session_state(&input.state)?;
    let gates = OperationGates::new(&input.authority_refs, &input.resource_refs, &input.carrier_refs);
    let diagnostics = admission_diagnostics(&input.authority_refs, &input.resource_refs)?;
    if !diagnostics.is_empty() {
        return deny_operation(operation, &state, None, gates, diagnostics);
    }
    let transition = evaluate_protocol_endpoint_transition(TransitionInput {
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
    pass_operation(operation, &state, None, &next_state, gates)
}

fn endpoint_for_role(
    endpoints: &[super::kinds::ProtocolEndpoint],
    role: &str,
) -> Result<super::kinds::ProtocolEndpoint> {
    endpoints
        .iter()
        .find(|endpoint| endpoint.role == role)
        .cloned()
        .ok_or_else(|| ProtocolError::artifact(format!("missing endpoint for role {role}")))
}
