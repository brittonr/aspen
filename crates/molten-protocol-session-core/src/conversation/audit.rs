//! The protocol session lifecycle gate: replays the install and every passing operation from the
//! supplied evidence and emits a canonical gate receipt that grants no authority.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod checks;
mod replay;

use super::wire::*;

type Value = molten_preserves_core::model::PackedValue;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;
type ExchangeMessage = super::kinds::ExchangeMessage;
type OperationReceipt = super::kinds::OperationReceipt;
type LifecycleGate = super::kinds::LifecycleGate;
type LifecycleGateInput = super::kinds::LifecycleGateInput;
type DialogState = super::kinds::DialogState;

const PROTOCOL_SESSION_GATE_RECEIPT_SCHEMA: &str = molten_preserves_core::schema::PROTOCOL_SESSION_GATE_RECEIPT_SCHEMA;
const MAX_PROTOCOL_ITEMS: usize = crate::rules::MAX_PROTOCOL_ITEMS;
const MAX_PROTOCOL_STEPS: usize = crate::rules::MAX_PROTOCOL_STEPS;

/// The parsed evidence of one lifecycle gate.
pub(crate) struct GateEvidence {
    install: super::kinds::InstallReceipt,
    initial_states: Vec<DialogState>,
    operation_receipts: Vec<OperationReceipt>,
    messages: Vec<ExchangeMessage>,
    next_states: Vec<DialogState>,
}

struct GateReceiptValueInput<'a> {
    decision: &'a str,
    install_ref: &'a str,
    protocol_ref: &'a str,
    session_ids: &'a [String],
    initial_state_refs: &'a [String],
    operation_refs: &'a [String],
    message_refs: &'a [String],
    final_state_refs: &'a [String],
    diagnostics: &'a [String],
}

pub fn gate_lifecycle(
    input: LifecycleGateInput,
    projector: &impl crate::choreography::Projector,
) -> Result<LifecycleGate> {
    gate_lifecycle_with_diagnostics(input, Vec::new(), projector)
}

/// Gates a session lifecycle, adding the caller's diagnostics to the replay diagnostics.
// r[impl molten.fabric_transport.no_std_protocol_session_kernel]
pub fn gate_lifecycle_with_diagnostics(
    input: LifecycleGateInput,
    extra_diagnostics: Vec<String>,
    projector: &impl crate::choreography::Projector,
) -> Result<LifecycleGate> {
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: extra_diagnostics.len(),
            maximum: MAX_PROTOCOL_ITEMS,
        },
        "protocol gate extra diagnostics",
    )?;
    let parsed = parse_gate_evidence(input)?;
    let mut diagnostics = checks::gate_diagnostics(&parsed, projector)?;
    diagnostics.extend(extra_diagnostics);
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let initial_state_refs = state_refs(&parsed.initial_states);
    let operation_refs =
        parsed.operation_receipts.iter().map(|receipt| receipt.receipt_ref.clone()).collect::<Vec<_>>();
    let message_refs = parsed.messages.iter().map(|message| message.message_ref.clone()).collect::<Vec<_>>();
    let final_state_refs = parsed
        .next_states
        .iter()
        .filter(|state| replay::is_terminal_local_state(&state.local_state))
        .map(|state| state.state_ref.clone())
        .collect::<Vec<_>>();
    let session_ids = collect_dialog_ids(&parsed.initial_states)?;
    let receipt_value = gate_receipt_value(&GateReceiptValueInput {
        decision,
        install_ref: &parsed.install.receipt_ref,
        protocol_ref: &parsed.install.manifest.manifest_ref,
        session_ids: &session_ids,
        initial_state_refs: &initial_state_refs,
        operation_refs: &operation_refs,
        message_refs: &message_refs,
        final_state_refs: &final_state_refs,
        diagnostics: &diagnostics,
    })?;
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert_eq!(initial_state_refs.len(), parsed.initial_states.len());
    Ok(LifecycleGate {
        receipt_ref: canonical_hash(&receipt_value),
        decision: decision.to_string(),
        install_ref: parsed.install.receipt_ref,
        protocol_ref: parsed.install.manifest.manifest_ref,
        session_ids,
        initial_state_count: parsed.initial_states.len(),
        operation_count: parsed.operation_receipts.len(),
        message_count: parsed.messages.len(),
        final_state_count: final_state_refs.len(),
        diagnostics,
        value: receipt_value,
    })
}

pub fn parse_lifecycle_gate_receipt(value: &Value) -> Result<super::kinds::LifecycleGateReceipt> {
    let fields = simple_record(
        value,
        molten_preserves_core::view::FieldLabel("protocol-session-gate-receipt-v1"),
        11,
        "expected <protocol-session-gate-receipt-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        PROTOCOL_SESSION_GATE_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("protocol session gate receipt schema"),
    )?;
    let checks = parse_checks(&fields[10])?;
    require_check(
        &checks,
        "protocol-session-gate-is-not-authority",
        molten_preserves_core::view::FieldLabel("protocol session gate receipt"),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    crate::rules::validate_gate_decision(
        &decision,
        molten_preserves_core::view::FieldLabel("protocol session gate decision"),
    )?;
    let session_ids = parse_string_sequence(&fields[4], "sessions")?;
    for session_id in &session_ids {
        crate::rules::validate_conversation_id(session_id)?;
    }
    debug_assert_eq!(fields.len(), 11);
    debug_assert!(!decision.is_empty());
    Ok(super::kinds::LifecycleGateReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        install_ref: record_ref(&fields[2], "install")?,
        protocol_ref: record_ref(&fields[3], "protocol")?,
        session_ids,
        initial_state_refs: parse_ref_sequence(&fields[5], "initial-states")?,
        operation_refs: parse_ref_sequence(&fields[6], "operations")?,
        message_refs: parse_ref_sequence(&fields[7], "messages")?,
        final_state_refs: parse_ref_sequence(&fields[8], "final-states")?,
        diagnostics: parse_string_sequence(&fields[9], "diagnostics")?,
    })
}

/// A one-line summary of an install receipt, operation receipt, or session gate receipt.
pub fn exchange_summary(value: &Value) -> Result<String> {
    if is_record(value, "protocol-install-receipt-v1", 12) {
        let install = super::admit::parse_install_receipt(value)?;
        return Ok(format!(
            "protocol install receipt ref={} decision={} protocol={} endpoints={} diagnostics={}",
            install.receipt_ref,
            install.decision,
            install.manifest.protocol_id,
            install.endpoints.len(),
            install.diagnostics.len()
        ));
    }
    if is_record(value, "protocol-operation-receipt-v1", 15) {
        let receipt = super::steps::parse_operation_receipt(value)?;
        return Ok(format!(
            "protocol operation receipt ref={} decision={} operation={} session={} role={} sequence={}",
            receipt.receipt_ref,
            receipt.decision,
            receipt.operation,
            receipt.session_id,
            receipt.role,
            receipt.sequence
        ));
    }
    if is_record(value, "protocol-session-gate-receipt-v1", 11) {
        let receipt = parse_lifecycle_gate_receipt(value)?;
        debug_assert!(!receipt.receipt_ref.is_empty());
        debug_assert!(!receipt.decision.is_empty());
        return Ok(format!(
            "protocol session gate receipt ref={} decision={} protocol={} sessions={} operations={} diagnostics={}",
            receipt.receipt_ref,
            receipt.decision,
            receipt.protocol_ref,
            receipt.session_ids.len(),
            receipt.operation_refs.len(),
            receipt.diagnostics.len()
        ));
    }
    Err(KernelError::artifact("unsupported protocol summary record"))
}

fn parse_gate_evidence(input: LifecycleGateInput) -> Result<GateEvidence> {
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: input.initial_states.len(),
            maximum: MAX_PROTOCOL_ITEMS,
        },
        "protocol gate initial states",
    )?;
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: input.operation_receipts.len(),
            maximum: MAX_PROTOCOL_STEPS,
        },
        "protocol gate operations",
    )?;
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: input.messages.len(),
            maximum: MAX_PROTOCOL_STEPS,
        },
        "protocol gate messages",
    )?;
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: input.next_states.len(),
            maximum: MAX_PROTOCOL_STEPS,
        },
        "protocol gate next states",
    )?;
    debug_assert!(input.initial_states.len() <= MAX_PROTOCOL_ITEMS);
    debug_assert!(input.operation_receipts.len() <= MAX_PROTOCOL_STEPS);
    Ok(GateEvidence {
        install: super::admit::parse_install_receipt(&input.install_receipt)?,
        initial_states: parse_all(&input.initial_states, super::admit::parse_dialog_state)?,
        operation_receipts: parse_all(&input.operation_receipts, super::steps::parse_operation_receipt)?,
        messages: parse_all(&input.messages, super::steps::parse_exchange_message)?,
        next_states: parse_all(&input.next_states, super::admit::parse_dialog_state)?,
    })
}

fn parse_all<T>(values: &[Value], parse: fn(&Value) -> Result<T>) -> Result<Vec<T>> {
    values.iter().map(parse).collect()
}

fn collect_dialog_ids(states: &[DialogState]) -> Result<Vec<String>> {
    let mut sessions: Vec<String> = Vec::with_capacity(states.len());
    for state in states {
        if !sessions.iter().any(|session| session == &state.session_id) {
            sessions.push(state.session_id.clone());
        }
    }
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: sessions.len(),
            maximum: MAX_PROTOCOL_ITEMS,
        },
        "protocol gate sessions",
    )?;
    Ok(sessions)
}

fn state_refs(states: &[DialogState]) -> Vec<String> {
    states.iter().map(|state| state.state_ref.clone()).collect()
}

fn gate_receipt_value(input: &GateReceiptValueInput<'_>) -> Result<Value> {
    crate::rules::validate_gate_decision(
        input.decision,
        molten_preserves_core::view::FieldLabel("protocol session gate receipt decision"),
    )?;
    crate::rules::validate_refs(input.initial_state_refs, "protocol gate initial state ref")?;
    crate::rules::validate_refs(input.operation_refs, "protocol gate operation ref")?;
    crate::rules::validate_refs(input.message_refs, "protocol gate message ref")?;
    crate::rules::validate_refs(input.final_state_refs, "protocol gate final state ref")?;
    for session_id in input.session_ids {
        crate::rules::validate_conversation_id(session_id)?;
    }
    let gate_status = if input.decision == "pass" { "pass" } else { "fail" };
    debug_assert!(matches!(input.decision, "pass" | "deny"));
    debug_assert_eq!(gate_status == "pass", input.decision == "pass");
    let check = |name: &str, status: &str| record("check", vec![string(name), string(status)]);
    Ok(record("protocol-session-gate-receipt-v1", vec![
        string(PROTOCOL_SESSION_GATE_RECEIPT_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("install", vec![string(input.install_ref)]),
        record("protocol", vec![string(input.protocol_ref)]),
        record("sessions", vec![strings_sequence(input.session_ids)]),
        record("initial-states", vec![refs_sequence(input.initial_state_refs)]),
        record("operations", vec![refs_sequence(input.operation_refs)]),
        record("messages", vec![refs_sequence(input.message_refs)]),
        record("final-states", vec![refs_sequence(input.final_state_refs)]),
        record("diagnostics", vec![strings_sequence(input.diagnostics)]),
        record("checks", vec![sequence(vec![
            check("install-replay", gate_status),
            check("projected-operation-replay", gate_status),
            check("terminal-session-state", gate_status),
            check("transport-neutral-message", gate_status),
            check("protocol-session-gate-is-not-authority", "pass"),
        ])]),
    ]))
}
