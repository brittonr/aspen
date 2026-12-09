//! The pure endpoint transition: whether one send, receive, choice, or offer follows the
//! projected local state, and the local state it leaves.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type ProtocolError = crate::denial::ProtocolError;
type Result<T, E = ProtocolError> = crate::denial::Result<T, E>;
type Decision = super::super::kinds::ProtocolEndpointTransitionDecision;
type Input<'a> = super::super::kinds::ProtocolEndpointTransitionInput<'a>;
type ProtocolLocalBranch = crate::choreography::endpoint::ProtocolLocalBranch;
type ProtocolLocalState = crate::choreography::endpoint::ProtocolLocalState;
type ProtocolLocalTerminal = crate::choreography::endpoint::ProtocolLocalTerminal;
type ProtocolMessage = super::super::kinds::ProtocolMessage;
type ProtocolSessionState = super::super::kinds::ProtocolSessionState;
/// The next local state, when the transition passes, and the seen-message refs after it.
type Moved = (Option<ProtocolLocalState>, Vec<String>);

/// Decides one endpoint transition against the prior state's projected actions, and checks a
/// proposed next state against the state the transition derives.
// r[impl molten.fabric_transport.no_std_protocol_session_kernel]
pub fn evaluate_protocol_endpoint_transition(input: Input<'_>) -> Result<Decision> {
    crate::rules::validate_name(input.operation, "protocol endpoint operation")?;
    crate::rules::validate_name(input.label, "protocol endpoint transition label")?;
    if let Some(peer) = input.peer {
        crate::rules::validate_name(peer, "protocol endpoint transition peer")?;
    }
    if let Some(payload_tag) = input.payload_tag {
        crate::rules::validate_name(payload_tag, "protocol endpoint transition payload tag")?;
    }
    let mut diagnostics = Vec::new();
    let (next_local_state, seen_message_refs) = match input.operation {
        "send" => transition_send(input, &mut diagnostics)?,
        "receive" => transition_receive(input, &mut diagnostics),
        "branch" => transition_branch(input, &mut diagnostics),
        "offer" => transition_offer(input, &mut diagnostics),
        _ => {
            diagnostics.push(super::super::PROTOCOL_TRANSITION_UNSUPPORTED_OPERATION.to_string());
            (None, input.prior.seen_message_refs.clone())
        }
    };
    if let (Some(next), Some(expected_local_state)) = (input.next, next_local_state.as_ref()) {
        validate_transition_next_state(input.prior, next, expected_local_state, &seen_message_refs, &mut diagnostics);
    }
    let decision = if diagnostics.is_empty() && next_local_state.is_some() {
        "pass"
    } else {
        "deny"
    };
    Ok(Decision {
        decision: decision.to_string(),
        diagnostics,
        next_local_state,
        seen_message_refs,
    })
}

fn unchanged(input: Input<'_>) -> Moved {
    (None, input.prior.seen_message_refs.clone())
}

fn transition_send(
    input: Input<'_>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Result<Moved> {
    let Some(action) = input.prior.local_state.actions.first() else {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_SEND_EXPECTED.to_string());
        return Ok(unchanged(input));
    };
    let peer = input.peer.unwrap_or_default();
    let payload_tag = input.payload_tag.unwrap_or_default();
    if action.direction != "send"
        || action.peer != peer
        || action.label != input.label
        || action.payload_tag != payload_tag
    {
        diagnostics.push_item(format!("{} label={}", super::super::PROTOCOL_TRANSITION_SEND_MISMATCH, action.label));
        return Ok(unchanged(input));
    }
    if let Some(message) = input.message
        && !send_matches(input.prior, message, peer, input.label, payload_tag)
    {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_SEND_MISMATCH.to_string());
    }
    Ok((Some(consume_first_action(&input.prior.local_state)?), input.prior.seen_message_refs.clone()))
}

fn transition_receive(
    input: Input<'_>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Moved {
    let Some(message) = input.message else {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_MESSAGE_MISSING.to_string());
        return unchanged(input);
    };
    if input.prior.seen_message_refs.iter().any(|reference| reference == &message.message_ref) {
        diagnostics.push_item("duplicate protocol message replay".to_string());
        return unchanged(input);
    }
    let Some(action) = input.prior.local_state.actions.first() else {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_RECEIVE_EXPECTED.to_string());
        return unchanged(input);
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
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_RECEIVE_MISMATCH.to_string());
        return unchanged(input);
    }
    let mut seen = Vec::with_capacity(input.prior.seen_message_refs.len().saturating_add(1));
    seen.extend(input.prior.seen_message_refs.iter().cloned());
    seen.push(message.message_ref.clone());
    let next = ProtocolLocalState {
        actions: input.prior.local_state.actions[1..].to_vec(),
        terminal: input.prior.local_state.terminal.clone(),
    };
    (Some(next), seen)
}

fn transition_branch(
    input: Input<'_>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> Moved {
    let ProtocolLocalTerminal::InternalChoice(branches) = &input.prior.local_state.terminal else {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_BRANCH_EXPECTED.to_string());
        return unchanged(input);
    };
    let Some(branch) = branch_for_label(branches, input.label) else {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_BRANCH_MISSING.to_string());
        return unchanged(input);
    };
    (Some(branch_state(branch)), input.prior.seen_message_refs.clone())
}

fn transition_offer(input: Input<'_>, diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>) -> Moved {
    let ProtocolLocalTerminal::Offer { from_role, branches } = &input.prior.local_state.terminal else {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_OFFER_EXPECTED.to_string());
        return unchanged(input);
    };
    if input.peer.is_some_and(|peer| peer != from_role) {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_OFFER_EXPECTED.to_string());
        return unchanged(input);
    }
    let Some(branch) = branch_for_label(branches, input.label) else {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_OFFER_MISSING.to_string());
        return unchanged(input);
    };
    (Some(branch_state(branch)), input.prior.seen_message_refs.clone())
}

fn send_matches(
    prior: &ProtocolSessionState,
    message: &ProtocolMessage,
    peer: &str,
    label: &str,
    payload_tag: &str,
) -> bool {
    message.protocol_ref == prior.protocol_ref
        && message.session_id == prior.session_id
        && message.from_role == prior.role
        && message.to_role == peer
        && message.label == label
        && message.payload_tag == payload_tag
        && message.sequence == prior.sequence
}

fn validate_transition_next_state(
    prior: &ProtocolSessionState,
    next: &ProtocolSessionState,
    expected_local_state: &ProtocolLocalState,
    seen_message_refs: &[String],
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) {
    if next.protocol_ref != prior.protocol_ref || next.session_id != prior.session_id || next.role != prior.role {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_NEXT_BINDING.to_string());
    }
    if next.sequence != prior.sequence.saturating_add(1) {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_NEXT_SEQUENCE.to_string());
    }
    if &next.local_state != expected_local_state {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_NEXT_STATE.to_string());
    }
    if next.seen_message_refs != seen_message_refs {
        diagnostics.push_item(super::super::PROTOCOL_TRANSITION_SEEN_MESSAGES.to_string());
    }
}

fn consume_first_action(local_state: &ProtocolLocalState) -> Result<ProtocolLocalState> {
    let Some((_, rest)) = local_state.actions.split_first() else {
        return Err(ProtocolError::artifact("cannot advance local state with no actions"));
    };
    Ok(ProtocolLocalState {
        actions: rest.to_vec(),
        terminal: local_state.terminal.clone(),
    })
}

/// The linear local state a chosen or offered branch continues with.
fn branch_state(branch: &ProtocolLocalBranch) -> ProtocolLocalState {
    ProtocolLocalState {
        actions: branch.actions.clone(),
        terminal: ProtocolLocalTerminal::End,
    }
}

fn branch_for_label<'a>(branches: &'a [ProtocolLocalBranch], label: &str) -> Option<&'a ProtocolLocalBranch> {
    branches.iter().find(|branch| branch.label == label)
}
