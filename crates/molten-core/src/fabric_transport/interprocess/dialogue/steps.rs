//! Session phase transitions.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The participant role a begin command requires and the shell action it triggers.
pub(super) struct Initiation {
    pub(super) required_role: EndpointParticipantRole,
    pub(super) action: SessionShellAction,
}

pub(super) fn transition_begin(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
    observed_descriptor_ref: &str,
    callback_generation: u64,
    initiation: Initiation,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[CrossProcessSessionPhase::Planned])?;
    validate_session_callback(state, callback_generation)?;
    if state.identity.local_role != initiation.required_role {
        return Err(vec![CrossProcessTransportIssue::ParticipantRoleMismatch]);
    }
    if observed_descriptor_ref != state.identity.descriptor_ref {
        return Err(vec![CrossProcessTransportIssue::EndpointIdentityMismatch]);
    }
    applied_session(state, CrossProcessSessionPhase::Dialing, initiation.action)
}

pub(super) fn transition_established(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
    observed_peer_context_ref: &str,
    callback_generation: u64,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[CrossProcessSessionPhase::Dialing])?;
    validate_session_callback(state, callback_generation)?;
    if observed_peer_context_ref != state.identity.expected_peer_context_ref {
        return Err(vec![CrossProcessTransportIssue::PeerContextMismatch]);
    }
    applied_session(state, CrossProcessSessionPhase::Active, SessionShellAction::DeliverEstablished)
}

#[derive(Clone, Copy)]
pub(super) struct FrameCallbackMeta {
    pub(super) payload_bytes: u64,
    pub(super) callback_generation: u64,
}

pub(super) fn transition_queue_frame(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
    meta: FrameCallbackMeta,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[CrossProcessSessionPhase::Active])?;
    validate_session_callback(state, meta.callback_generation)?;
    validate_frame_size(state, meta.payload_bytes)?;
    let next_queued = checked_add(ByteAdd {
        current: state.queued_bytes,
        added: meta.payload_bytes,
    })
    .map_err(|issue| vec![issue])?;
    if next_queued > state.resources.max_queued_bytes {
        return Err(vec![CrossProcessTransportIssue::SessionQueueLimitExceeded]);
    }
    let mut next = state.clone();
    next.phase = CrossProcessSessionPhase::Queued;
    next.queued_bytes = next_queued;
    debug_assert_eq!(next.phase, CrossProcessSessionPhase::Queued);
    debug_assert!(next.queued_bytes <= state.resources.max_queued_bytes);
    Ok(CrossProcessSessionTransition {
        next,
        action: SessionShellAction::QueueFrame,
    })
}

pub(super) fn transition_frame_submitted(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
    meta: FrameCallbackMeta,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[CrossProcessSessionPhase::Queued])?;
    validate_session_callback(state, meta.callback_generation)?;
    if meta.payload_bytes == 0 || meta.payload_bytes != state.queued_bytes {
        return Err(vec![CrossProcessTransportIssue::SessionAccountingMismatch]);
    }
    let next_inflight = checked_add(ByteAdd {
        current: state.inflight_bytes,
        added: meta.payload_bytes,
    })
    .map_err(|issue| vec![issue])?;
    if next_inflight > state.resources.max_inflight_bytes {
        return Err(vec![CrossProcessTransportIssue::SessionInflightLimitExceeded]);
    }
    let mut next = state.clone();
    next.phase = CrossProcessSessionPhase::AwaitingAcknowledgement;
    next.queued_bytes = 0;
    next.inflight_bytes = next_inflight;
    next.frames_submitted = checked_increment(state.frames_submitted).map_err(|issue| vec![issue])?;
    next.delivery = DeliveryOutcome::Pending;
    next.retry = RetryDisposition::UnsafeWithoutReconciliation;
    debug_assert_eq!(next.queued_bytes, 0);
    debug_assert!(next.inflight_bytes <= state.resources.max_inflight_bytes);
    Ok(CrossProcessSessionTransition {
        next,
        action: SessionShellAction::WriteFrame,
    })
}

pub(super) fn transition_acknowledged(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
    meta: FrameCallbackMeta,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[CrossProcessSessionPhase::AwaitingAcknowledgement])?;
    validate_session_callback(state, meta.callback_generation)?;
    if meta.payload_bytes == 0 || meta.payload_bytes != state.inflight_bytes {
        return Err(vec![CrossProcessTransportIssue::SessionAccountingMismatch]);
    }
    let mut next = state.clone();
    next.phase = CrossProcessSessionPhase::Active;
    next.inflight_bytes = 0;
    next.frames_acknowledged = checked_increment(state.frames_acknowledged).map_err(|issue| vec![issue])?;
    next.delivery = DeliveryOutcome::Delivered;
    next.retry = RetryDisposition::NotApplicable;
    Ok(CrossProcessSessionTransition {
        next,
        action: SessionShellAction::DeliverAcknowledgement,
    })
}

pub(super) fn transition_receive_frame(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
    meta: FrameCallbackMeta,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[
        CrossProcessSessionPhase::Active,
        CrossProcessSessionPhase::Queued,
        CrossProcessSessionPhase::AwaitingAcknowledgement,
    ])?;
    validate_session_callback(state, meta.callback_generation)?;
    validate_frame_size(state, meta.payload_bytes)?;
    let mut next = state.clone();
    next.frames_received = checked_increment(state.frames_received).map_err(|issue| vec![issue])?;
    // Receiving the opposite direction does not acknowledge an outstanding send.
    // The existing active-only path remains byte-for-byte unchanged.
    if state.phase == CrossProcessSessionPhase::Active {
        next.delivery = DeliveryOutcome::Delivered;
        next.retry = RetryDisposition::NotApplicable;
    }
    Ok(CrossProcessSessionTransition {
        next,
        action: SessionShellAction::DeliverFrame,
    })
}

pub(super) fn transition_begin_drain(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[CrossProcessSessionPhase::Active])?;
    applied_session(state, CrossProcessSessionPhase::Draining, SessionShellAction::StopNewFrames)
}

pub(super) fn transition_close(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[CrossProcessSessionPhase::Active, CrossProcessSessionPhase::Draining])?;
    if state.queued_bytes != 0 || state.inflight_bytes != 0 {
        return Err(vec![CrossProcessTransportIssue::SessionWorkRemains]);
    }
    let mut next = state.clone();
    next.phase = CrossProcessSessionPhase::Closing;
    next.terminal_class = Some(SessionTerminalClass::Clean);
    Ok(CrossProcessSessionTransition {
        next,
        action: SessionShellAction::CloseConnection,
    })
}

pub(super) fn transition_cancel(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[
        CrossProcessSessionPhase::Planned,
        CrossProcessSessionPhase::Dialing,
        CrossProcessSessionPhase::Active,
        CrossProcessSessionPhase::Queued,
        CrossProcessSessionPhase::AwaitingAcknowledgement,
        CrossProcessSessionPhase::Draining,
    ])?;
    let mut next = state.clone();
    next.phase = CrossProcessSessionPhase::Closing;
    next.delivery = delivery_after_terminal(state, false);
    next.retry = retry_for_delivery(next.delivery);
    next.queued_bytes = 0;
    next.inflight_bytes = 0;
    next.terminal_class = Some(SessionTerminalClass::Cancelled);
    debug_assert_eq!(next.phase, CrossProcessSessionPhase::Closing);
    debug_assert_eq!(next.queued_bytes, 0);
    Ok(CrossProcessSessionTransition {
        next,
        action: SessionShellAction::CloseConnection,
    })
}

pub(super) fn transition_fail(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
    class: SessionTerminalClass,
    delivery_definitive: bool,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[
        CrossProcessSessionPhase::Planned,
        CrossProcessSessionPhase::Dialing,
        CrossProcessSessionPhase::Active,
        CrossProcessSessionPhase::Queued,
        CrossProcessSessionPhase::AwaitingAcknowledgement,
        CrossProcessSessionPhase::Draining,
    ])?;
    let mut next = state.clone();
    next.phase = CrossProcessSessionPhase::Closing;
    next.delivery = delivery_after_terminal(state, delivery_definitive);
    next.retry = retry_for_delivery(next.delivery);
    next.queued_bytes = 0;
    next.inflight_bytes = 0;
    next.terminal_class = Some(class);
    debug_assert_eq!(next.phase, CrossProcessSessionPhase::Closing);
    debug_assert_eq!(next.terminal_class, Some(class));
    Ok(CrossProcessSessionTransition {
        next,
        action: SessionShellAction::CloseConnection,
    })
}

pub(super) fn transition_begin_cleanup(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[CrossProcessSessionPhase::Closing])?;
    applied_session(state, CrossProcessSessionPhase::Cleaning, SessionShellAction::PersistCleanup)
}

pub(super) fn transition_complete_cleanup(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
    cleanup_evidence_ref: &str,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    require_session_phase(state, command, &[CrossProcessSessionPhase::Cleaning])?;
    let mut issues = Vec::new();
    validate_ref(crate::shared::FieldTag("session-cleanup-evidence-ref"), cleanup_evidence_ref, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut next = state.clone();
    next.phase = CrossProcessSessionPhase::Closed;
    next.cleanup_evidence_ref = Some(cleanup_evidence_ref.to_string());
    Ok(CrossProcessSessionTransition {
        next,
        action: SessionShellAction::None,
    })
}
