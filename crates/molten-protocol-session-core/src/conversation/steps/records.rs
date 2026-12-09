//! Operation receipts and the session states a passing operation advances to.

use super::super::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Value = molten_preserves_core::model::PackedValue;
type ProtocolError = crate::denial::ProtocolError;
type Result<T, E = ProtocolError> = crate::denial::Result<T, E>;
type ProtocolLocalState = crate::choreography::endpoint::ProtocolLocalState;
type ProtocolMessage = super::super::kinds::ProtocolMessage;
type ProtocolOperationReceipt = super::super::kinds::ProtocolOperationReceipt;
type ProtocolOperationRun = super::super::kinds::ProtocolOperationRun;
type ProtocolSessionState = super::super::kinds::ProtocolSessionState;

const PROTOCOL_OPERATION_RECEIPT_SCHEMA: &str = molten_preserves_core::schema::PROTOCOL_OPERATION_RECEIPT_SCHEMA;

/// The fields of one canonical operation receipt.
pub struct OperationReceiptValueInput<'a> {
    pub operation: &'a str,
    pub decision: &'a str,
    pub protocol_ref: &'a str,
    pub session_id: &'a str,
    pub role: &'a str,
    pub prior_state_ref: &'a str,
    pub message_ref: Option<&'a str>,
    pub next_state_ref: Option<&'a str>,
    pub sequence: u64,
    pub authority_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub carrier_refs: &'a [String],
    pub diagnostics: &'a [String],
}

pub fn operation_receipt_value(input: &OperationReceiptValueInput<'_>) -> Result<Value> {
    crate::rules::validate_refs(input.authority_refs, "protocol operation authority ref")?;
    crate::rules::validate_refs(input.resource_refs, "protocol operation resource ref")?;
    crate::rules::validate_refs(input.carrier_refs, "protocol operation carrier ref")?;
    Ok(record("protocol-operation-receipt-v1", vec![
        string(PROTOCOL_OPERATION_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("protocol", vec![string(input.protocol_ref)]),
        record("session", vec![string(input.session_id)]),
        record("role", vec![string(input.role)]),
        record("prior-state", vec![string(input.prior_state_ref)]),
        record("message", vec![optional_ref_value(input.message_ref)]),
        record("next-state", vec![optional_ref_value(input.next_state_ref)]),
        record("sequence", vec![u64_value(input.sequence)]),
        record("authority", vec![refs_sequence(input.authority_refs)]),
        record("resource", vec![refs_sequence(input.resource_refs)]),
        record("carrier", vec![refs_sequence(input.carrier_refs)]),
        record("diagnostics", vec![strings_sequence(input.diagnostics)]),
        checks_value(&[
            "projected-local-state",
            "sequence-window",
            "decision-before-side-effects",
        ]),
    ]))
}

pub fn parse_protocol_operation_receipt(value: &Value) -> Result<ProtocolOperationReceipt> {
    let fields =
        simple_record(value, "protocol-operation-receipt-v1", 15, "expected <protocol-operation-receipt-v1 ...>")?;
    require_schema(&fields[0], PROTOCOL_OPERATION_RECEIPT_SCHEMA, "protocol operation receipt schema")?;
    Ok(ProtocolOperationReceipt {
        receipt_ref: canonical_hash(value),
        operation: record_string(&fields[1], "operation")?,
        decision: record_string(&fields[2], "decision")?,
        protocol_ref: record_ref(&fields[3], "protocol")?,
        session_id: record_string(&fields[4], "session")?,
        role: record_string(&fields[5], "role")?,
        prior_state_ref: record_ref(&fields[6], "prior-state")?,
        message_ref: record_optional_ref(&fields[7], "message")?,
        next_state_ref: record_optional_ref(&fields[8], "next-state")?,
        sequence: record_u64(&fields[9], "sequence")?,
        authority_refs: parse_ref_sequence(&fields[10], "authority")?,
        resource_refs: parse_ref_sequence(&fields[11], "resource")?,
        carrier_refs: parse_ref_sequence(&fields[12], "carrier")?,
        diagnostics: parse_string_sequence(&fields[13], "diagnostics")?,
        value: value.clone(),
    })
}

/// The authority, resource, and carrier refs an operation receipt binds.
#[derive(Clone, Copy)]
pub(crate) struct OperationGates<'a> {
    authority_refs: &'a [String],
    resource_refs: &'a [String],
    carrier_refs: &'a [String],
}

impl<'a> OperationGates<'a> {
    pub(crate) fn new(authority_refs: &'a [String], resource_refs: &'a [String], carrier_refs: &'a [String]) -> Self {
        Self {
            authority_refs,
            resource_refs,
            carrier_refs,
        }
    }
}

pub(crate) fn pass_operation(
    operation: &str,
    prior: &ProtocolSessionState,
    message: Option<&ProtocolMessage>,
    next: &ProtocolSessionState,
    gates: OperationGates<'_>,
) -> Result<ProtocolOperationRun> {
    let receipt_value = operation_receipt_value(&OperationReceiptValueInput {
        operation,
        decision: "pass",
        protocol_ref: &prior.protocol_ref,
        session_id: &prior.session_id,
        role: &prior.role,
        prior_state_ref: &prior.state_ref,
        message_ref: message.map(|value| value.message_ref.as_str()),
        next_state_ref: Some(&next.state_ref),
        sequence: prior.sequence,
        authority_refs: gates.authority_refs,
        resource_refs: gates.resource_refs,
        carrier_refs: gates.carrier_refs,
        diagnostics: &[],
    })?;
    Ok(ProtocolOperationRun {
        decision: "pass".to_string(),
        message: message.cloned(),
        next_state: Some(next.clone()),
        receipt: parse_protocol_operation_receipt(&receipt_value)?,
    })
}

pub(crate) fn deny_operation(
    operation: &str,
    prior: &ProtocolSessionState,
    message: Option<&ProtocolMessage>,
    gates: OperationGates<'_>,
    diagnostics: Vec<String>,
) -> Result<ProtocolOperationRun> {
    let receipt_value = operation_receipt_value(&OperationReceiptValueInput {
        operation,
        decision: "deny",
        protocol_ref: &prior.protocol_ref,
        session_id: &prior.session_id,
        role: &prior.role,
        prior_state_ref: &prior.state_ref,
        message_ref: message.map(|value| value.message_ref.as_str()),
        next_state_ref: None,
        sequence: prior.sequence,
        authority_refs: gates.authority_refs,
        resource_refs: gates.resource_refs,
        carrier_refs: gates.carrier_refs,
        diagnostics: &diagnostics,
    })?;
    Ok(ProtocolOperationRun {
        decision: "deny".to_string(),
        message: None,
        next_state: None,
        receipt: parse_protocol_operation_receipt(&receipt_value)?,
    })
}

/// The state a passing transition advances `prior` to; `missing_next` refuses a transition
/// without a next local state.
pub(crate) fn advance_from(
    prior: &ProtocolSessionState,
    transition: super::super::kinds::ProtocolEndpointTransitionDecision,
    missing_next: &str,
) -> Result<ProtocolSessionState> {
    let next_local_state = transition.next_local_state.ok_or_else(|| ProtocolError::artifact(missing_next))?;
    advance_state(prior, next_local_state, prior.sequence.saturating_add(1), transition.seen_message_refs)
}

fn advance_state(
    prior: &ProtocolSessionState,
    local_state: ProtocolLocalState,
    sequence_value: u64,
    seen_message_refs: Vec<String>,
) -> Result<ProtocolSessionState> {
    let local_value = super::super::admit::protocol_local_state_value(&local_state)?;
    let state_value =
        super::super::admit::protocol_session_state_value(&super::super::kinds::ProtocolSessionStateInput {
            protocol_ref: prior.protocol_ref.clone(),
            session_id: prior.session_id.clone(),
            role: prior.role.clone(),
            sequence: sequence_value,
            endpoint: prior.endpoint.value.clone(),
            local_state: local_value,
            seen_message_refs,
            authority_refs: prior.authority_refs.clone(),
            resource_refs: prior.resource_refs.clone(),
        })?;
    super::super::admit::parse_protocol_session_state(&state_value)
}

/// The admission refusal for missing authority or resource evidence; empty when both are present.
pub(crate) fn admission_diagnostics(authority_refs: &[String], resource_refs: &[String]) -> Result<Vec<String>> {
    crate::rules::validate_refs(authority_refs, "protocol operation authority ref")?;
    crate::rules::validate_refs(resource_refs, "protocol operation resource ref")?;
    if authority_refs.is_empty() {
        return Ok(vec!["missing protocol authority evidence".to_string()]);
    }
    if resource_refs.is_empty() {
        return Ok(vec!["missing protocol resource evidence".to_string()]);
    }
    Ok(Vec::new())
}

pub(crate) fn required_message(run: &ProtocolOperationRun) -> Result<ProtocolMessage> {
    run.message
        .clone()
        .ok_or_else(|| ProtocolError::artifact("expected protocol message in pass operation"))
}

pub(crate) fn required_next_state(run: &ProtocolOperationRun) -> Result<ProtocolSessionState> {
    run.next_state
        .clone()
        .ok_or_else(|| ProtocolError::artifact("expected next protocol state in pass operation"))
}
