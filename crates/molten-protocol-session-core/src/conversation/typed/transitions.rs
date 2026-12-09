//! Sans-I/O facade transitions: the same endpoint transition the session operations use, bound
//! into a canonical facade transition record with its explicit receipt inputs.

use molten_preserves_core::bounded::VecSink;

use super::super::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Value = molten_preserves_core::model::PackedValue;
type ProtocolError = crate::denial::ProtocolError;
type Result<T, E = ProtocolError> = crate::denial::Result<T, E>;
type ProtocolMessage = super::super::kinds::ProtocolMessage;
type ProtocolSessionState = super::super::kinds::ProtocolSessionState;
type TransitionInput<'a> = super::super::kinds::ProtocolEndpointTransitionInput<'a>;
/// The candidate message and next state a facade transition yields.
type Outcome = (Option<ProtocolMessage>, Option<ProtocolSessionState>);

const PROTOCOL_FACADE_TRANSITION_SCHEMA: &str = "molten.protocol.facade-transition.v1";
const FACADE_REF_CAPACITY_OVERFLOW: &str = "protocol facade receipt input ref capacity overflow";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolFacadeTransitionInput {
    pub operation: String,
    pub state: Value,
    pub peer: Option<String>,
    pub label: String,
    pub payload_tag: Option<String>,
    pub body_or_ref: Option<Value>,
    pub message: Option<Value>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolFacadeTransition {
    pub decision: String,
    pub operation: String,
    pub message_descriptor: Option<ProtocolMessage>,
    pub next_state: Option<ProtocolSessionState>,
    pub receipt_input_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: Value,
}

/// Evaluates one facade operation without shell effects and records its receipt inputs.
// r[impl molten.fabric_transport.no_std_protocol_session_kernel]
pub fn evaluate_protocol_facade_transition(input: ProtocolFacadeTransitionInput) -> Result<ProtocolFacadeTransition> {
    crate::rules::validate_name(&input.operation, "protocol facade operation")?;
    crate::rules::validate_name(&input.label, "protocol facade label")?;
    if let Some(peer) = &input.peer {
        crate::rules::validate_name(peer, "protocol facade peer")?;
    }
    if let Some(payload_tag) = &input.payload_tag {
        crate::rules::validate_name(payload_tag, "protocol facade payload tag")?;
    }
    crate::rules::validate_refs(&input.evidence_refs, "protocol facade evidence ref")?;
    let state = super::super::admit::parse_protocol_session_state(&input.state)?;
    let mut diagnostics = super::super::steps::admission_diagnostics(&input.authority_refs, &input.resource_refs)?;
    let (message_descriptor, next_state) = if diagnostics.is_empty() {
        match input.operation.as_str() {
            "send" => facade_send(&input, &state, &mut diagnostics)?,
            "receive" => facade_receive(&input, &state, &mut diagnostics)?,
            "branch" | "offer" => (None, facade_branch(&input, &state, &mut diagnostics)?),
            _ => {
                diagnostics.push(super::super::PROTOCOL_TRANSITION_UNSUPPORTED_OPERATION.to_string());
                (None, None)
            }
        }
    } else {
        (None, None)
    };
    let decision = if diagnostics.is_empty() && next_state.is_some() {
        "pass"
    } else {
        "deny"
    };
    let receipt_input_refs = receipt_input_refs(&input)?;
    let value = transition_value(&TransitionRecord {
        decision,
        operation: &input.operation,
        prior: &state,
        message_ref: message_descriptor.as_ref().map(|message| message.message_ref.as_str()),
        next_state_ref: next_state.as_ref().map(|next| next.state_ref.as_str()),
        receipt_input_refs: &receipt_input_refs,
        diagnostics: &diagnostics,
    })?;
    Ok(ProtocolFacadeTransition {
        decision: decision.to_string(),
        operation: input.operation,
        message_descriptor,
        next_state,
        receipt_input_refs,
        diagnostics,
        value,
    })
}

struct TransitionRecord<'a> {
    decision: &'a str,
    operation: &'a str,
    prior: &'a ProtocolSessionState,
    message_ref: Option<&'a str>,
    next_state_ref: Option<&'a str>,
    receipt_input_refs: &'a [String],
    diagnostics: &'a [String],
}

fn transition_value(input: &TransitionRecord<'_>) -> Result<Value> {
    crate::rules::validate_gate_decision(input.decision, "protocol facade transition decision")?;
    crate::rules::validate_name(input.operation, "protocol facade transition operation")?;
    crate::rules::require_ref(&input.prior.protocol_ref, "protocol facade transition protocol ref")?;
    crate::rules::validate_session_id(&input.prior.session_id)?;
    crate::rules::validate_name(&input.prior.role, "protocol facade transition role")?;
    crate::rules::require_ref(&input.prior.state_ref, "protocol facade transition prior state ref")?;
    if let Some(message_ref) = input.message_ref {
        crate::rules::require_ref(message_ref, "protocol facade transition message ref")?;
    }
    if let Some(next_state_ref) = input.next_state_ref {
        crate::rules::require_ref(next_state_ref, "protocol facade transition next state ref")?;
    }
    crate::rules::validate_refs(input.receipt_input_refs, "protocol facade transition receipt input ref")?;
    Ok(record("protocol-facade-transition-v1", vec![
        string(PROTOCOL_FACADE_TRANSITION_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("operation", vec![string(input.operation)]),
        record("protocol", vec![string(&input.prior.protocol_ref)]),
        record("session", vec![string(&input.prior.session_id)]),
        record("role", vec![string(&input.prior.role)]),
        record("prior-state", vec![string(&input.prior.state_ref)]),
        record("message", vec![optional_ref_value(input.message_ref)]),
        record("next-state", vec![optional_ref_value(input.next_state_ref)]),
        record("receipt-inputs", vec![refs_sequence(input.receipt_input_refs)]),
        record("diagnostics", vec![strings_sequence(input.diagnostics)]),
        record("checks", vec![sequence(transition_checks(input.decision))]),
    ]))
}

fn facade_send(
    input: &ProtocolFacadeTransitionInput,
    state: &ProtocolSessionState,
    diagnostics: &mut impl VecSink<String>,
) -> Result<Outcome> {
    let Some(peer) = input.peer.as_deref() else {
        diagnostics.push_item("protocol facade send requires a peer".to_string());
        return Ok((None, None));
    };
    let Some(payload_tag) = input.payload_tag.as_deref() else {
        diagnostics.push_item("protocol facade send requires a payload tag".to_string());
        return Ok((None, None));
    };
    let Some(body_or_ref) = input.body_or_ref.clone() else {
        diagnostics.push_item("protocol facade send requires a body or content ref".to_string());
        return Ok((None, None));
    };
    let message_value = super::super::steps::protocol_message_value(&super::super::kinds::ProtocolMessageInput {
        protocol_ref: state.protocol_ref.clone(),
        session_id: state.session_id.clone(),
        from_role: state.role.clone(),
        to_role: peer.to_string(),
        label: input.label.clone(),
        payload_tag: payload_tag.to_string(),
        body_or_ref,
        sequence: state.sequence,
        evidence_refs: receipt_input_refs(input)?,
    })?;
    let candidate = super::super::steps::parse_protocol_message(&message_value)?;
    let transition = super::super::steps::evaluate_protocol_endpoint_transition(TransitionInput {
        operation: "send",
        prior: state,
        peer: Some(peer),
        label: &input.label,
        payload_tag: Some(payload_tag),
        message: Some(&candidate),
        next: None,
    })?;
    advance(state, transition, Some(candidate), diagnostics)
}

fn facade_receive(
    input: &ProtocolFacadeTransitionInput,
    state: &ProtocolSessionState,
    diagnostics: &mut impl VecSink<String>,
) -> Result<Outcome> {
    let Some(message_value) = input.message.as_ref() else {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_MESSAGE_MISSING.to_string());
        return Ok((None, None));
    };
    let candidate = super::super::steps::parse_protocol_message(message_value)?;
    let transition = super::super::steps::evaluate_protocol_endpoint_transition(TransitionInput {
        operation: "receive",
        prior: state,
        peer: Some(&candidate.from_role),
        label: &candidate.label,
        payload_tag: Some(&candidate.payload_tag),
        message: Some(&candidate),
        next: None,
    })?;
    advance(state, transition, Some(candidate), diagnostics)
}

fn facade_branch(
    input: &ProtocolFacadeTransitionInput,
    state: &ProtocolSessionState,
    diagnostics: &mut impl VecSink<String>,
) -> Result<Option<ProtocolSessionState>> {
    let transition = super::super::steps::evaluate_protocol_endpoint_transition(TransitionInput {
        operation: &input.operation,
        prior: state,
        peer: input.peer.as_deref(),
        label: &input.label,
        payload_tag: input.payload_tag.as_deref(),
        message: None,
        next: None,
    })?;
    Ok(advance(state, transition, None, diagnostics)?.1)
}

/// The candidate and next state of a passing transition; a denied one only adds its diagnostics.
fn advance(
    state: &ProtocolSessionState,
    transition: super::super::kinds::ProtocolEndpointTransitionDecision,
    candidate: Option<ProtocolMessage>,
    diagnostics: &mut impl VecSink<String>,
) -> Result<Outcome> {
    if transition.decision != "pass" {
        diagnostics.extend_items(transition.diagnostics);
        return Ok((None, None));
    }
    let next =
        super::super::steps::advance_from(state, transition, "protocol facade transition missing next local state")?;
    Ok((candidate, Some(next)))
}

/// The caller's evidence refs followed by the authority and resource refs.
fn receipt_input_refs(input: &ProtocolFacadeTransitionInput) -> Result<Vec<String>> {
    let capacity = input
        .evidence_refs
        .len()
        .checked_add(input.authority_refs.len())
        .and_then(|count| count.checked_add(input.resource_refs.len()))
        .ok_or_else(|| ProtocolError::artifact(FACADE_REF_CAPACITY_OVERFLOW))?;
    let mut refs = Vec::with_capacity(capacity);
    refs.extend(input.evidence_refs.iter().cloned());
    refs.extend(input.authority_refs.iter().cloned());
    refs.extend(input.resource_refs.iter().cloned());
    Ok(refs)
}

fn transition_checks(decision: &str) -> Vec<Value> {
    let status = super::pass_fail(decision == "pass");
    [
        ("sans-io-transition-core", status),
        ("explicit-receipt-inputs", status),
        ("no-shell-effects", "pass"),
        ("transport-neutral-message", "pass"),
        ("no-chorus-runtime", "pass"),
    ]
    .iter()
    .map(|(name, check_status)| record("check", vec![string(name), string(check_status)]))
    .collect()
}
