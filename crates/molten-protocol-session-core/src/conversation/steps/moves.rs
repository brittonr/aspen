//! The pure endpoint transition: whether one send, receive, choice, or offer follows the
//! projected local state, and the local state it leaves.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;
type Decision = super::super::kinds::EndpointTransitionDecision;
type Input<'a> = super::super::kinds::EndpointTransitionInput<'a>;
type LocalArm = crate::choreography::endpoint::LocalArm;
type LocalState = crate::choreography::endpoint::LocalState;
type LocalTerminal = crate::choreography::endpoint::LocalTerminal;
type ExchangeMessage = super::super::kinds::ExchangeMessage;
type DialogState = super::super::kinds::DialogState;
/// The next local state (when the transition passes), seen-message refs, and any diagnostics.
type Moved = (Option<LocalState>, Vec<String>, Vec<String>);

/// Decides one endpoint transition against the prior state's projected actions, and checks a
/// proposed next state against the state the transition derives.
// r[impl molten.fabric_transport.no_std_protocol_session_kernel]
pub fn evaluate_endpoint_transition(input: Input<'_>) -> Result<Decision> {
    crate::rules::validate_name(
        input.operation,
        molten_preserves_core::view::FieldLabel("protocol endpoint operation"),
    )?;
    crate::rules::validate_name(
        input.label,
        molten_preserves_core::view::FieldLabel("protocol endpoint transition label"),
    )?;
    if let Some(peer) = input.peer {
        crate::rules::validate_name(
            peer,
            molten_preserves_core::view::FieldLabel("protocol endpoint transition peer"),
        )?;
    }
    if let Some(payload_tag) = input.payload_tag {
        crate::rules::validate_name(
            payload_tag,
            molten_preserves_core::view::FieldLabel("protocol endpoint transition payload tag"),
        )?;
    }
    let (next_local_state, seen_message_refs, mut diagnostics) = match input.operation {
        "send" => transition_send(input)?,
        "receive" => transition_receive(input),
        "branch" => transition_branch(input),
        "offer" => transition_offer(input),
        _ => denied(input, super::super::PROTOCOL_TRANSITION_UNSUPPORTED_OPERATION.to_string()),
    };
    if let (Some(next), Some(expected_local_state)) = (input.next, next_local_state.as_ref()) {
        diagnostics.extend(validate_transition_next_state(input.prior, next, expected_local_state, &seen_message_refs));
    }
    let decision = if diagnostics.is_empty() && next_local_state.is_some() {
        "pass"
    } else {
        "deny"
    };
    debug_assert_eq!(decision == "pass", diagnostics.is_empty() && next_local_state.is_some());
    debug_assert!(!input.operation.is_empty());
    Ok(Decision {
        decision: decision.to_string(),
        diagnostics,
        next_local_state,
        seen_message_refs,
    })
}

fn denied(input: Input<'_>, diagnostic: String) -> Moved {
    (None, input.prior.seen_message_refs.clone(), vec![diagnostic])
}

fn transition_send(input: Input<'_>) -> Result<Moved> {
    let Some(action) = input.prior.local_state.actions.first() else {
        return Ok(denied(input, super::super::PROTOCOL_TRANSITION_SEND_EXPECTED.to_string()));
    };
    let peer = input.peer.unwrap_or_default();
    let payload_tag = input.payload_tag.unwrap_or_default();
    let has_direction_or_peer_mismatch = action.direction != "send" || action.peer != peer;
    let has_label_or_payload_mismatch = action.label != input.label || action.payload_tag != payload_tag;
    if has_direction_or_peer_mismatch || has_label_or_payload_mismatch {
        return Ok(denied(
            input,
            format!("{} label={}", super::super::PROTOCOL_TRANSITION_SEND_MISMATCH, action.label),
        ));
    }
    let mut diagnostics = Vec::new();
    if let Some(message) = input.message
        && !send_matches(input.prior, message, SendExpectation {
            peer,
            label: input.label,
            payload_tag,
        })
    {
        diagnostics.push(super::super::PROTOCOL_TRANSITION_SEND_MISMATCH.to_string());
    }
    let next = consume_first_action(&input.prior.local_state)?;
    debug_assert_eq!(action.direction, "send");
    debug_assert_eq!(next.actions.len().saturating_add(1), input.prior.local_state.actions.len());
    Ok((Some(next), input.prior.seen_message_refs.clone(), diagnostics))
}

fn transition_receive(input: Input<'_>) -> Moved {
    let Some(message) = input.message else {
        return denied(input, super::super::PROTOCOL_TRANSITION_MESSAGE_MISSING.to_string());
    };
    if input.prior.seen_message_refs.iter().any(|reference| reference == &message.message_ref) {
        return denied(input, "duplicate protocol message replay".to_string());
    }
    let Some(action) = input.prior.local_state.actions.first() else {
        return denied(input, super::super::PROTOCOL_TRANSITION_RECEIVE_EXPECTED.to_string());
    };
    let is_expected = action.direction == "recv"
        && message.protocol_ref == input.prior.protocol_ref
        && message.session_id == input.prior.session_id
        && message.from_role == action.peer
        && message.to_role == input.prior.role
        && message.label == action.label
        && message.payload_tag == action.payload_tag
        && message.sequence == input.prior.sequence;
    if !is_expected {
        return denied(input, super::super::PROTOCOL_TRANSITION_RECEIVE_MISMATCH.to_string());
    }
    let mut seen = Vec::with_capacity(input.prior.seen_message_refs.len().saturating_add(1));
    seen.extend(input.prior.seen_message_refs.iter().cloned());
    seen.push(message.message_ref.clone());
    let next = LocalState {
        actions: input.prior.local_state.actions[1..].to_vec(),
        terminal: input.prior.local_state.terminal.clone(),
    };
    debug_assert_eq!(seen.len(), input.prior.seen_message_refs.len().saturating_add(1));
    debug_assert_eq!(next.actions.len().saturating_add(1), input.prior.local_state.actions.len());
    (Some(next), seen, Vec::new())
}

fn transition_branch(input: Input<'_>) -> Moved {
    let LocalTerminal::InternalChoice(branches) = &input.prior.local_state.terminal else {
        return denied(input, super::super::PROTOCOL_TRANSITION_BRANCH_EXPECTED.to_string());
    };
    let Some(branch) = branch_for_label(branches, input.label) else {
        return denied(input, super::super::PROTOCOL_TRANSITION_BRANCH_MISSING.to_string());
    };
    (Some(branch_state(branch)), input.prior.seen_message_refs.clone(), Vec::new())
}

fn transition_offer(input: Input<'_>) -> Moved {
    let LocalTerminal::Offer { from_role, branches } = &input.prior.local_state.terminal else {
        return denied(input, super::super::PROTOCOL_TRANSITION_OFFER_EXPECTED.to_string());
    };
    if input.peer.is_some_and(|peer| peer != from_role) {
        return denied(input, super::super::PROTOCOL_TRANSITION_OFFER_EXPECTED.to_string());
    }
    let Some(branch) = branch_for_label(branches, input.label) else {
        return denied(input, super::super::PROTOCOL_TRANSITION_OFFER_MISSING.to_string());
    };
    (Some(branch_state(branch)), input.prior.seen_message_refs.clone(), Vec::new())
}

struct SendExpectation<'a> {
    peer: &'a str,
    label: &'a str,
    payload_tag: &'a str,
}

fn send_matches(prior: &DialogState, message: &ExchangeMessage, expected: SendExpectation<'_>) -> bool {
    message.protocol_ref == prior.protocol_ref
        && message.session_id == prior.session_id
        && message.from_role == prior.role
        && message.to_role == expected.peer
        && message.label == expected.label
        && message.payload_tag == expected.payload_tag
        && message.sequence == prior.sequence
}

fn validate_transition_next_state(
    prior: &DialogState,
    next: &DialogState,
    expected_local_state: &LocalState,
    seen_message_refs: &[String],
) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if next.protocol_ref != prior.protocol_ref || next.session_id != prior.session_id || next.role != prior.role {
        diagnostics.push(super::super::PROTOCOL_TRANSITION_NEXT_BINDING.to_string());
    }
    if next.sequence != prior.sequence.saturating_add(1) {
        diagnostics.push(super::super::PROTOCOL_TRANSITION_NEXT_SEQUENCE.to_string());
    }
    if &next.local_state != expected_local_state {
        diagnostics.push(super::super::PROTOCOL_TRANSITION_NEXT_STATE.to_string());
    }
    if next.seen_message_refs != seen_message_refs {
        diagnostics.push(super::super::PROTOCOL_TRANSITION_SEEN_MESSAGES.to_string());
    }
    diagnostics
}

fn consume_first_action(local_state: &LocalState) -> Result<LocalState> {
    let Some((_, rest)) = local_state.actions.split_first() else {
        return Err(KernelError::artifact("cannot advance local state with no actions"));
    };
    Ok(LocalState {
        actions: rest.to_vec(),
        terminal: local_state.terminal.clone(),
    })
}

/// The linear local state a chosen or offered branch continues with.
fn branch_state(branch: &LocalArm) -> LocalState {
    LocalState {
        actions: branch.actions.clone(),
        terminal: LocalTerminal::End,
    }
}

fn branch_for_label<'a>(branches: &'a [LocalArm], label: &str) -> Option<&'a LocalArm> {
    branches.iter().find(|branch| branch.label == label)
}
