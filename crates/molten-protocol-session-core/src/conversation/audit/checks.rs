//! The consistency diagnostics of a lifecycle gate: install replay, state, message, and operation
//! bindings, and the replay of every passing operation.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type Result<T, E = crate::denial::KernelError> = crate::denial::Result<T, E>;
type GateEvidence = super::GateEvidence;
type ExchangeMessage = super::ExchangeMessage;
type OperationReceipt = super::OperationReceipt;
type DialogState = super::DialogState;

pub(super) fn gate_diagnostics(
    parsed: &GateEvidence,
    projector: &impl crate::choreography::Projector,
) -> Result<Vec<String>> {
    let mut diagnostics = Vec::with_capacity(8);
    if parsed.install.decision != "pass" {
        diagnostics.push("protocol session gate requires a passing install receipt".to_string());
    }
    match super::super::admit::install_exchange_manifest(&parsed.install.manifest, projector) {
        Ok(recomputed) => {
            if recomputed.receipt_ref != parsed.install.receipt_ref {
                diagnostics.push("protocol install receipt does not replay from manifest".to_string());
            }
        }
        Err(error) => diagnostics.push(format!("protocol install replay failed: {}", error.rendered())),
    }
    if parsed.initial_states.is_empty() {
        diagnostics.push("protocol session gate requires initial state evidence".to_string());
    }
    if parsed.operation_receipts.is_empty() {
        diagnostics.push("protocol session gate requires operation receipt evidence".to_string());
    }
    for state in &parsed.initial_states {
        diagnostics.extend(initial_state_diagnostics(parsed, state));
    }
    for message in &parsed.messages {
        diagnostics.extend(message_diagnostics(parsed, message));
    }
    for receipt in &parsed.operation_receipts {
        diagnostics.extend(operation_diagnostics(parsed, receipt)?);
    }
    for state in &parsed.initial_states {
        diagnostics.extend(super::replay::terminal_trace_diagnostics(parsed, state));
    }
    debug_assert!(!parsed.install.receipt_ref.is_empty());
    debug_assert!(parsed.install.decision == "pass" || !diagnostics.is_empty());
    Ok(diagnostics)
}

fn initial_state_diagnostics(parsed: &GateEvidence, state: &DialogState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(4);
    if state.protocol_ref != parsed.install.manifest.manifest_ref {
        diagnostics.push(format!("initial state {} protocol does not match install", state.state_ref));
    }
    if state.endpoint.protocol_ref != state.protocol_ref {
        diagnostics.push(format!("initial state {} endpoint protocol mismatch", state.state_ref));
    }
    if !parsed.install.endpoints.iter().any(|endpoint| endpoint.endpoint_ref == state.endpoint.endpoint_ref) {
        diagnostics.push(format!("initial state {} endpoint is not installed", state.state_ref));
    }
    if !parsed.install.manifest.roles.iter().any(|role| role == &state.role) {
        diagnostics.push(format!("initial state {} role is not in manifest", state.state_ref));
    }
    diagnostics
}

fn message_diagnostics(parsed: &GateEvidence, message: &ExchangeMessage) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(4);
    let manifest = &parsed.install.manifest;
    if message.protocol_ref != manifest.manifest_ref {
        diagnostics.push(format!("protocol message {} protocol does not match install", message.message_ref));
    }
    if !manifest.roles.iter().any(|role| role == &message.from_role) {
        diagnostics.push(format!("protocol message {} sender role is not in manifest", message.message_ref));
    }
    if !manifest.roles.iter().any(|role| role == &message.to_role) {
        diagnostics.push(format!("protocol message {} receiver role is not in manifest", message.message_ref));
    }
    if !manifest.payloads.iter().any(|payload| payload.tag == message.payload_tag) {
        diagnostics.push(format!("protocol message {} payload tag is not declared", message.message_ref));
    }
    diagnostics
}

fn operation_diagnostics(parsed: &GateEvidence, receipt: &OperationReceipt) -> Result<Vec<String>> {
    let mut diagnostics = Vec::with_capacity(8);
    let reference = &receipt.receipt_ref;
    if !matches!(receipt.decision.as_str(), "pass" | "deny") {
        diagnostics.push(format!("protocol operation {reference} has unsupported decision"));
    }
    if !matches!(receipt.operation.as_str(), "send" | "receive" | "branch" | "offer") {
        diagnostics.push(format!("protocol operation {reference} has unsupported operation"));
    }
    if receipt.protocol_ref != parsed.install.manifest.manifest_ref {
        diagnostics.push(format!("protocol operation {reference} protocol does not match install"));
    }
    let Some(prior) = super::replay::find_state(parsed, &receipt.prior_state_ref) else {
        diagnostics.push(format!("protocol operation {reference} prior state is missing"));
        return Ok(diagnostics);
    };
    diagnostics.extend(prior_diagnostics(receipt, prior));
    let message = match &receipt.message_ref {
        Some(message_ref) => {
            let found = parsed.messages.iter().find(|message| &message.message_ref == message_ref);
            if found.is_none() {
                diagnostics.push(format!("protocol operation {reference} message is missing"));
            }
            found
        }
        None => None,
    };
    if let Some(message) = message {
        diagnostics.extend(message_binding_diagnostics(receipt, prior, message));
    }
    match receipt.decision.as_str() {
        "pass" => diagnostics.extend(super::replay::pass_diagnostics(parsed, receipt, prior, message)),
        "deny" => diagnostics.extend(deny_diagnostics(receipt)),
        _ => {}
    }
    debug_assert_eq!(prior.state_ref, receipt.prior_state_ref);
    debug_assert!(!reference.is_empty());
    Ok(diagnostics)
}

fn prior_diagnostics(receipt: &OperationReceipt, prior: &DialogState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(3);
    let reference = &receipt.receipt_ref;
    if receipt.session_id != prior.session_id {
        diagnostics.push(format!("protocol operation {reference} session does not match prior state"));
    }
    if receipt.role != prior.role {
        diagnostics.push(format!("protocol operation {reference} role does not match prior state"));
    }
    if receipt.sequence != prior.sequence {
        diagnostics.push(format!("protocol operation {reference} sequence does not match prior state"));
    }
    diagnostics
}

fn message_binding_diagnostics(
    receipt: &OperationReceipt,
    prior: &DialogState,
    message: &ExchangeMessage,
) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(3);
    let reference = &receipt.receipt_ref;
    if message.protocol_ref != prior.protocol_ref || message.session_id != prior.session_id {
        diagnostics.push(format!("protocol operation {reference} message session binding mismatch"));
    }
    if receipt.operation == "send" && message.from_role != prior.role {
        diagnostics.push(format!("protocol operation {reference} send message sender mismatch"));
    }
    if receipt.operation == "receive" && message.to_role != prior.role {
        diagnostics.push(format!("protocol operation {reference} receive message receiver mismatch"));
    }
    diagnostics
}

fn deny_diagnostics(receipt: &OperationReceipt) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(2);
    if receipt.next_state_ref.is_some() {
        diagnostics.push(format!("protocol operation {} deny unexpectedly has next state", receipt.receipt_ref));
    }
    if receipt.diagnostics.is_empty() {
        diagnostics.push(format!("protocol operation {} deny is missing diagnostics", receipt.receipt_ref));
    }
    diagnostics
}
