//! Replays passing operations from their prior states and walks each role to a terminal state.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type ProtocolError = crate::denial::ProtocolError;
type Result<T, E = ProtocolError> = crate::denial::Result<T, E>;
type GateEvidence = super::GateEvidence;
type ProtocolLocalState = crate::choreography::endpoint::ProtocolLocalState;
type ProtocolLocalTerminal = crate::choreography::endpoint::ProtocolLocalTerminal;
type ProtocolMessage = super::ProtocolMessage;
type ProtocolOperationReceipt = super::ProtocolOperationReceipt;
type ProtocolOperationRun = super::super::kinds::ProtocolOperationRun;
type ProtocolSessionState = super::ProtocolSessionState;

/// Checks a passing operation's next state and replays the operation from its prior state.
pub(super) fn pass_diagnostics(
    parsed: &GateEvidence,
    receipt: &ProtocolOperationReceipt,
    prior: &ProtocolSessionState,
    message: Option<&ProtocolMessage>,
) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(5);
    let reference = &receipt.receipt_ref;
    let Some(next_ref) = &receipt.next_state_ref else {
        diagnostics.push(format!("protocol operation {reference} pass is missing next state"));
        return diagnostics;
    };
    let Some(next) = find_state(parsed, next_ref) else {
        diagnostics.push(format!("protocol operation {reference} next state is missing"));
        return diagnostics;
    };
    if next.protocol_ref != prior.protocol_ref || next.session_id != prior.session_id || next.role != prior.role {
        diagnostics.push(format!("protocol operation {reference} next state binding mismatch"));
    }
    if next.sequence != prior.sequence.saturating_add(1) {
        diagnostics.push(format!("protocol operation {reference} next sequence is not prior+1"));
    }
    match rerun_operation(receipt, prior, message, next) {
        Ok(replayed) => diagnostics.extend(replayed_diagnostics(receipt, &replayed)),
        Err(error) => diagnostics.push(format!("protocol operation {reference} replay failed: {}", error.rendered())),
    }
    diagnostics
}

fn rerun_operation(
    receipt: &ProtocolOperationReceipt,
    prior: &ProtocolSessionState,
    message: Option<&ProtocolMessage>,
    next: &ProtocolSessionState,
) -> Result<ProtocolOperationRun> {
    match receipt.operation.as_str() {
        "send" => {
            let message = message.ok_or_else(|| ProtocolError::artifact("send replay requires message"))?;
            let evidence_refs =
                send_evidence_prefix(&message.evidence_refs, &receipt.authority_refs, &receipt.resource_refs)?;
            super::super::steps::send_protocol_message(super::super::kinds::ProtocolSendInput {
                state: prior.value.clone(),
                to_role: message.to_role.clone(),
                label: message.label.clone(),
                payload_tag: message.payload_tag.clone(),
                body_or_ref: message.body_or_ref.clone(),
                authority_refs: receipt.authority_refs.clone(),
                resource_refs: receipt.resource_refs.clone(),
                evidence_refs,
            })
        }
        "receive" => {
            let message = message.ok_or_else(|| ProtocolError::artifact("receive replay requires message"))?;
            super::super::steps::receive_protocol_message(super::super::kinds::ProtocolReceiveInput {
                state: prior.value.clone(),
                message: message.value.clone(),
                authority_refs: receipt.authority_refs.clone(),
                resource_refs: receipt.resource_refs.clone(),
                carrier_refs: receipt.carrier_refs.clone(),
            })
        }
        "branch" => super::super::steps::choose_protocol_branch(branch_input(receipt, prior, next, "branch")?),
        "offer" => super::super::steps::offer_protocol_branch(branch_input(receipt, prior, next, "offer")?),
        value => Err(ProtocolError::artifact(format!("unsupported protocol operation replay {value}"))),
    }
}

fn branch_input(
    receipt: &ProtocolOperationReceipt,
    prior: &ProtocolSessionState,
    next: &ProtocolSessionState,
    operation: &str,
) -> Result<super::super::kinds::ProtocolBranchOperationInput> {
    Ok(super::super::kinds::ProtocolBranchOperationInput {
        state: prior.value.clone(),
        label: transition_branch_label(prior, next, operation)?,
        authority_refs: receipt.authority_refs.clone(),
        resource_refs: receipt.resource_refs.clone(),
        carrier_refs: receipt.carrier_refs.clone(),
    })
}

fn replayed_diagnostics(receipt: &ProtocolOperationReceipt, replayed: &ProtocolOperationRun) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(3);
    let reference = &receipt.receipt_ref;
    if replayed.receipt.receipt_ref != receipt.receipt_ref {
        diagnostics.push(format!("protocol operation {reference} receipt does not replay"));
    }
    if replayed.receipt.message_ref != receipt.message_ref {
        diagnostics.push(format!("protocol operation {reference} message ref does not replay"));
    }
    if replayed.receipt.next_state_ref != receipt.next_state_ref {
        diagnostics.push(format!("protocol operation {reference} next state ref does not replay"));
    }
    diagnostics
}

/// The caller evidence of a sent message: its evidence refs before the authority and resource
/// refs the send appended.
fn send_evidence_prefix(
    evidence_refs: &[String],
    authority_refs: &[String],
    resource_refs: &[String],
) -> Result<Vec<String>> {
    let suffix_count = authority_refs
        .len()
        .checked_add(resource_refs.len())
        .ok_or_else(|| ProtocolError::artifact("protocol evidence suffix overflow"))?;
    let Some(prefix_count) = evidence_refs.len().checked_sub(suffix_count) else {
        return Err(ProtocolError::artifact("protocol message evidence is missing gate refs"));
    };
    let (prefix, suffix) = evidence_refs.split_at(prefix_count);
    let (authority, resource) = suffix.split_at(authority_refs.len());
    if authority != authority_refs {
        return Err(ProtocolError::artifact("protocol message evidence authority suffix mismatch"));
    }
    if resource != resource_refs {
        return Err(ProtocolError::artifact("protocol message evidence resource suffix mismatch"));
    }
    Ok(prefix.to_vec())
}

/// The one branch label whose linear state equals `next`'s local state.
fn transition_branch_label(
    prior: &ProtocolSessionState,
    next: &ProtocolSessionState,
    operation: &str,
) -> Result<String> {
    let branches = match (operation, &prior.local_state.terminal) {
        ("branch", ProtocolLocalTerminal::InternalChoice(branches))
        | ("offer", ProtocolLocalTerminal::Offer { branches, .. }) => branches,
        _ => return Err(ProtocolError::artifact("protocol state does not contain requested branch shape")),
    };
    let mut matched = branches.iter().filter(|branch| {
        branch.actions == next.local_state.actions && next.local_state.terminal == ProtocolLocalTerminal::End
    });
    match (matched.next(), matched.next()) {
        (Some(branch), None) => Ok(branch.label.clone()),
        _ => Err(ProtocolError::artifact("protocol branch transition is ambiguous or missing")),
    }
}

/// Follows a role's unique passing successors from `state` to a terminal state.
pub(super) fn terminal_trace_diagnostics(parsed: &GateEvidence, state: &ProtocolSessionState) -> Vec<String> {
    let mut current_ref = state.state_ref.as_str();
    let (role, session) = (&state.role, &state.session_id);
    for _step in 0..crate::rules::MAX_PROTOCOL_STEPS {
        let Some(current) = find_state(parsed, current_ref) else {
            return vec![format!("protocol role {role} in {session} reaches missing state")];
        };
        if is_terminal_local_state(&current.local_state) {
            return Vec::new();
        }
        let mut successors = parsed
            .operation_receipts
            .iter()
            .filter(|receipt| receipt.decision == "pass" && receipt.prior_state_ref == current_ref);
        match (successors.next(), successors.next()) {
            (Some(receipt), None) => match receipt.next_state_ref.as_deref() {
                Some(reference) => current_ref = reference,
                None => {
                    return vec![format!(
                        "protocol role {role} in {session} has pass operation without next state"
                    )];
                }
            },
            (None, _) => {
                return vec![format!(
                    "protocol role {role} in {session} does not reach a terminal state"
                )];
            }
            (Some(_), Some(_)) => {
                return vec![format!(
                    "protocol role {role} in {session} has ambiguous state successors"
                )];
            }
        }
    }
    vec![format!("protocol role {role} in {session} exceeds replay step bound")]
}

pub(super) fn find_state<'a>(parsed: &'a GateEvidence, reference: &str) -> Option<&'a ProtocolSessionState> {
    parsed
        .initial_states
        .iter()
        .chain(parsed.next_states.iter())
        .find(|state| state.state_ref == reference)
}

pub(super) fn is_terminal_local_state(state: &ProtocolLocalState) -> bool {
    state.actions.is_empty() && matches!(state.terminal, ProtocolLocalTerminal::End)
}
