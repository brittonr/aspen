//! Operation receipts and the session states a passing operation advances to.

use super::super::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Value = molten_preserves_core::model::PackedValue;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;
type LocalState = crate::choreography::endpoint::LocalState;
type ExchangeMessage = super::super::kinds::ExchangeMessage;
type OperationReceipt = super::super::kinds::OperationReceipt;
type OperationRun = super::super::kinds::OperationRun;
type DialogState = super::super::kinds::DialogState;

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
    debug_assert!(!input.operation.is_empty());
    debug_assert!(!input.decision.is_empty());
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

pub fn parse_operation_receipt(value: &Value) -> Result<OperationReceipt> {
    let fields = simple_record(
        value,
        molten_preserves_core::view::FieldLabel("protocol-operation-receipt-v1"),
        15,
        "expected <protocol-operation-receipt-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        PROTOCOL_OPERATION_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("protocol operation receipt schema"),
    )?;
    let operation = record_string(&fields[1], "operation")?;
    debug_assert_eq!(fields.len(), 15);
    debug_assert!(!operation.is_empty());
    Ok(OperationReceipt {
        receipt_ref: canonical_hash(value),
        operation,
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
    prior: &DialogState,
    message: Option<&ExchangeMessage>,
    next: &DialogState,
    gates: OperationGates<'_>,
) -> Result<OperationRun> {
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
    let receipt = parse_operation_receipt(&receipt_value)?;
    debug_assert_eq!(receipt.decision, "pass");
    debug_assert_eq!(receipt.next_state_ref.as_deref(), Some(next.state_ref.as_str()));
    Ok(OperationRun {
        decision: "pass".to_string(),
        message: message.cloned(),
        next_state: Some(next.clone()),
        receipt,
    })
}

pub(crate) fn deny_operation(
    operation: &str,
    prior: &DialogState,
    message: Option<&ExchangeMessage>,
    gates: OperationGates<'_>,
    diagnostics: Vec<String>,
) -> Result<OperationRun> {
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
    let receipt = parse_operation_receipt(&receipt_value)?;
    debug_assert_eq!(receipt.decision, "deny");
    debug_assert!(receipt.next_state_ref.is_none());
    Ok(OperationRun {
        decision: "deny".to_string(),
        message: None,
        next_state: None,
        receipt,
    })
}

/// The state a passing transition advances `prior` to; `missing_next` refuses a transition
/// without a next local state.
pub(crate) fn advance_from(
    prior: &DialogState,
    transition: super::super::kinds::EndpointTransitionDecision,
    missing_next: &str,
) -> Result<DialogState> {
    let next_local_state = transition.next_local_state.ok_or_else(|| KernelError::artifact(missing_next))?;
    advance_state(prior, next_local_state, prior.sequence.saturating_add(1), transition.seen_message_refs)
}

fn advance_state(
    prior: &DialogState,
    local_state: LocalState,
    sequence_value: u64,
    seen_message_refs: Vec<String>,
) -> Result<DialogState> {
    let local_value = super::super::admit::local_state_value(&local_state)?;
    let state_value = super::super::admit::dialog_state_value(&super::super::kinds::DialogStateInput {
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
    super::super::admit::parse_dialog_state(&state_value)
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

pub(crate) fn required_message(run: &OperationRun) -> Result<ExchangeMessage> {
    run.message
        .clone()
        .ok_or_else(|| KernelError::artifact("expected protocol message in pass operation"))
}

pub(crate) fn required_next_state(run: &OperationRun) -> Result<DialogState> {
    run.next_state
        .clone()
        .ok_or_else(|| KernelError::artifact("expected next protocol state in pass operation"))
}
