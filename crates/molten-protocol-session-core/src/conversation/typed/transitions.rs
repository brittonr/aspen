//! Sans-I/O facade transitions: the same endpoint transition the session operations use, bound
//! into a canonical facade transition record with its explicit receipt inputs.

use super::super::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Value = molten_preserves_core::model::PackedValue;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;
type ExchangeMessage = super::super::kinds::ExchangeMessage;
type DialogState = super::super::kinds::DialogState;
type TransitionInput<'a> = super::super::kinds::EndpointTransitionInput<'a>;
/// The candidate message, next state, and diagnostics a facade transition yields.
type Outcome = (Option<ExchangeMessage>, Option<DialogState>, Vec<String>);

const PROTOCOL_FACADE_TRANSITION_SCHEMA: &str = "molten.protocol.facade-transition.v1";
const FACADE_REF_CAPACITY_OVERFLOW: &str = "protocol facade receipt input ref capacity overflow";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeStepInput {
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
pub struct FacadeStep {
    pub decision: String,
    pub operation: String,
    pub message_descriptor: Option<ExchangeMessage>,
    pub next_state: Option<DialogState>,
    pub receipt_input_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: Value,
}

/// Evaluates one facade operation without shell effects and records its receipt inputs.
// r[impl molten.fabric_transport.no_std_protocol_session_kernel]
pub fn evaluate_facade_step(input: FacadeStepInput) -> Result<FacadeStep> {
    crate::rules::validate_name(
        &input.operation,
        molten_preserves_core::view::FieldLabel("protocol facade operation"),
    )?;
    crate::rules::validate_name(&input.label, molten_preserves_core::view::FieldLabel("protocol facade label"))?;
    if let Some(peer) = &input.peer {
        crate::rules::validate_name(peer, molten_preserves_core::view::FieldLabel("protocol facade peer"))?;
    }
    if let Some(payload_tag) = &input.payload_tag {
        crate::rules::validate_name(
            payload_tag,
            molten_preserves_core::view::FieldLabel("protocol facade payload tag"),
        )?;
    }
    crate::rules::validate_refs(&input.evidence_refs, "protocol facade evidence ref")?;
    let state = super::super::admit::parse_dialog_state(&input.state)?;
    let mut diagnostics = super::super::steps::admission_diagnostics(&input.authority_refs, &input.resource_refs)?;
    let (message_descriptor, next_state) = if diagnostics.is_empty() {
        let (message_descriptor, next_state, step_diagnostics) = match input.operation.as_str() {
            "send" => facade_send(&input, &state)?,
            "receive" => facade_receive(&input, &state)?,
            "branch" | "offer" => facade_branch(&input, &state)?,
            _ => (None, None, vec![super::super::PROTOCOL_TRANSITION_UNSUPPORTED_OPERATION.to_string()]),
        };
        diagnostics.extend(step_diagnostics);
        (message_descriptor, next_state)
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
    debug_assert_eq!(decision == "pass", diagnostics.is_empty() && next_state.is_some());
    debug_assert!(!input.operation.is_empty());
    Ok(FacadeStep {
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
    prior: &'a DialogState,
    message_ref: Option<&'a str>,
    next_state_ref: Option<&'a str>,
    receipt_input_refs: &'a [String],
    diagnostics: &'a [String],
}

fn transition_value(input: &TransitionRecord<'_>) -> Result<Value> {
    crate::rules::validate_gate_decision(
        input.decision,
        molten_preserves_core::view::FieldLabel("protocol facade transition decision"),
    )?;
    crate::rules::validate_name(
        input.operation,
        molten_preserves_core::view::FieldLabel("protocol facade transition operation"),
    )?;
    crate::rules::require_ref(
        &input.prior.protocol_ref,
        molten_preserves_core::view::FieldLabel("protocol facade transition protocol ref"),
    )?;
    crate::rules::validate_conversation_id(&input.prior.session_id)?;
    crate::rules::validate_name(
        &input.prior.role,
        molten_preserves_core::view::FieldLabel("protocol facade transition role"),
    )?;
    crate::rules::require_ref(
        &input.prior.state_ref,
        molten_preserves_core::view::FieldLabel("protocol facade transition prior state ref"),
    )?;
    if let Some(message_ref) = input.message_ref {
        crate::rules::require_ref(
            message_ref,
            molten_preserves_core::view::FieldLabel("protocol facade transition message ref"),
        )?;
    }
    if let Some(next_state_ref) = input.next_state_ref {
        crate::rules::require_ref(
            next_state_ref,
            molten_preserves_core::view::FieldLabel("protocol facade transition next state ref"),
        )?;
    }
    crate::rules::validate_refs(input.receipt_input_refs, "protocol facade transition receipt input ref")?;
    debug_assert!(!input.decision.is_empty());
    debug_assert!(!input.prior.state_ref.is_empty());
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

fn facade_send(input: &FacadeStepInput, state: &DialogState) -> Result<Outcome> {
    let Some(peer) = input.peer.as_deref() else {
        return Ok((None, None, vec!["protocol facade send requires a peer".to_string()]));
    };
    let Some(payload_tag) = input.payload_tag.as_deref() else {
        return Ok((None, None, vec!["protocol facade send requires a payload tag".to_string()]));
    };
    let Some(body_or_ref) = input.body_or_ref.clone() else {
        return Ok((None, None, vec!["protocol facade send requires a body or content ref".to_string()]));
    };
    let message_value = super::super::steps::exchange_message_value(&super::super::kinds::ExchangeMessageInput {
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
    let candidate = super::super::steps::parse_exchange_message(&message_value)?;
    let transition = super::super::steps::evaluate_endpoint_transition(TransitionInput {
        operation: "send",
        prior: state,
        peer: Some(peer),
        label: &input.label,
        payload_tag: Some(payload_tag),
        message: Some(&candidate),
        next: None,
    })?;
    debug_assert_eq!(candidate.from_role, state.role);
    debug_assert_eq!(candidate.to_role, peer);
    advance(state, transition, Some(candidate))
}

fn facade_receive(input: &FacadeStepInput, state: &DialogState) -> Result<Outcome> {
    let Some(message_value) = input.message.as_ref() else {
        return Ok((None, None, vec![super::super::PROTOCOL_TRANSITION_MESSAGE_MISSING.to_string()]));
    };
    let candidate = super::super::steps::parse_exchange_message(message_value)?;
    let transition = super::super::steps::evaluate_endpoint_transition(TransitionInput {
        operation: "receive",
        prior: state,
        peer: Some(&candidate.from_role),
        label: &candidate.label,
        payload_tag: Some(&candidate.payload_tag),
        message: Some(&candidate),
        next: None,
    })?;
    advance(state, transition, Some(candidate))
}

fn facade_branch(input: &FacadeStepInput, state: &DialogState) -> Result<Outcome> {
    let transition = super::super::steps::evaluate_endpoint_transition(TransitionInput {
        operation: &input.operation,
        prior: state,
        peer: input.peer.as_deref(),
        label: &input.label,
        payload_tag: input.payload_tag.as_deref(),
        message: None,
        next: None,
    })?;
    advance(state, transition, None)
}

/// The candidate and next state of a passing transition; a denied one returns its diagnostics.
fn advance(
    state: &DialogState,
    transition: super::super::kinds::EndpointTransitionDecision,
    candidate: Option<ExchangeMessage>,
) -> Result<Outcome> {
    if transition.decision != "pass" {
        return Ok((None, None, transition.diagnostics));
    }
    let next =
        super::super::steps::advance_from(state, transition, "protocol facade transition missing next local state")?;
    Ok((candidate, Some(next), Vec::new()))
}

/// The caller's evidence refs followed by the authority and resource refs.
fn receipt_input_refs(input: &FacadeStepInput) -> Result<Vec<String>> {
    let total_refs = input
        .evidence_refs
        .len()
        .checked_add(input.authority_refs.len())
        .and_then(|count| count.checked_add(input.resource_refs.len()))
        .ok_or_else(|| KernelError::artifact(FACADE_REF_CAPACITY_OVERFLOW))?;
    let mut refs = Vec::with_capacity(total_refs);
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
