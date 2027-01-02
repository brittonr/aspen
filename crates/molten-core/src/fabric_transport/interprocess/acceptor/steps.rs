//! Listener phase transitions and their guards.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn transition_start(
    state: &CrossProcessListenerState,
    command: CrossProcessListenerCommandKind,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    require_listener_phase(state, command, &[CrossProcessListenerPhase::Planned])?;
    applied_listener(state, CrossProcessListenerPhase::Starting, ListenerShellAction::BindEndpoint)
}

pub(super) fn transition_ready(
    state: &CrossProcessListenerState,
    command: CrossProcessListenerCommandKind,
    readiness: ListenerReadinessObservation,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    require_listener_phase(state, command, &[CrossProcessListenerPhase::Starting])?;
    if !readiness.is_ready() {
        return Err(vec![CrossProcessTransportIssue::ListenerReadinessIncomplete]);
    }
    applied_listener(state, CrossProcessListenerPhase::Ready, ListenerShellAction::PublishDescriptor)
}

pub(super) fn transition_accept(
    state: &CrossProcessListenerState,
    command: CrossProcessListenerCommandKind,
    callback_generation: u64,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    require_listener_phase(state, command, &[CrossProcessListenerPhase::Ready])?;
    validate_listener_callback(state, callback_generation)?;
    if state.active_sessions >= state.max_sessions {
        return Err(vec![CrossProcessTransportIssue::ListenerSessionLimitExceeded]);
    }
    let mut next = state.clone();
    next.active_sessions = checked_increment(state.active_sessions).map_err(|issue| vec![issue])?;
    next.accepted_sessions = checked_increment(state.accepted_sessions).map_err(|issue| vec![issue])?;
    Ok(CrossProcessListenerTransition {
        next,
        action: ListenerShellAction::AcceptSession,
    })
}

pub(super) fn transition_session_terminal(
    state: &CrossProcessListenerState,
    command: CrossProcessListenerCommandKind,
    callback_generation: u64,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    require_listener_phase(state, command, &[CrossProcessListenerPhase::Ready, CrossProcessListenerPhase::Draining])?;
    validate_listener_callback(state, callback_generation)?;
    if state.active_sessions == 0 {
        return Err(vec![CrossProcessTransportIssue::ListenerHasNoActiveSessions]);
    }
    let mut next = state.clone();
    next.active_sessions = next.active_sessions.saturating_sub(1);
    Ok(CrossProcessListenerTransition {
        next,
        action: ListenerShellAction::None,
    })
}

pub(super) fn transition_drain(
    state: &CrossProcessListenerState,
    command: CrossProcessListenerCommandKind,
    reason: ListenerDrainReason,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    require_listener_phase(state, command, &[CrossProcessListenerPhase::Ready])?;
    let mut next = state.clone();
    next.phase = CrossProcessListenerPhase::Draining;
    next.drain_reason = Some(reason);
    next.terminal_class = Some(match reason {
        ListenerDrainReason::Cancellation => ListenerTerminalClass::Cancelled,
        ListenerDrainReason::RegistrationRevoked
        | ListenerDrainReason::CapabilityRevoked
        | ListenerDrainReason::ProfileRevoked => ListenerTerminalClass::Revoked,
        ListenerDrainReason::AdapterFailure => ListenerTerminalClass::Failed,
        ListenerDrainReason::Replacement => ListenerTerminalClass::Replaced,
        ListenerDrainReason::OperatorRequest => ListenerTerminalClass::Clean,
    });
    Ok(CrossProcessListenerTransition {
        next,
        action: ListenerShellAction::StopAccepting,
    })
}

pub(super) fn transition_forced_drain(
    state: &CrossProcessListenerState,
    command: CrossProcessListenerCommandKind,
    reason: ListenerDrainReason,
    terminal_class: ListenerTerminalClass,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    require_listener_phase(state, command, &[
        CrossProcessListenerPhase::Planned,
        CrossProcessListenerPhase::Starting,
        CrossProcessListenerPhase::Ready,
        CrossProcessListenerPhase::Draining,
    ])?;
    let mut next = state.clone();
    next.phase = if state.active_sessions == 0 {
        CrossProcessListenerPhase::Closing
    } else {
        CrossProcessListenerPhase::Draining
    };
    next.drain_reason = Some(reason);
    next.terminal_class = Some(terminal_class);
    debug_assert_eq!(next.drain_reason, Some(reason));
    debug_assert_eq!(next.terminal_class, Some(terminal_class));
    Ok(CrossProcessListenerTransition {
        next,
        action: if state.active_sessions == 0 {
            ListenerShellAction::CloseEndpoint
        } else {
            ListenerShellAction::StopAccepting
        },
    })
}

pub(super) fn transition_close(
    state: &CrossProcessListenerState,
    command: CrossProcessListenerCommandKind,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    require_listener_phase(state, command, &[
        CrossProcessListenerPhase::Planned,
        CrossProcessListenerPhase::Starting,
        CrossProcessListenerPhase::Ready,
        CrossProcessListenerPhase::Draining,
    ])?;
    if state.active_sessions != 0 {
        return Err(vec![CrossProcessTransportIssue::ListenerHasActiveSessions]);
    }
    let mut next = state.clone();
    next.phase = CrossProcessListenerPhase::Closing;
    if next.terminal_class.is_none() {
        next.terminal_class = Some(ListenerTerminalClass::Clean);
    }
    debug_assert_eq!(next.phase, CrossProcessListenerPhase::Closing);
    debug_assert!(next.terminal_class.is_some());
    Ok(CrossProcessListenerTransition {
        next,
        action: ListenerShellAction::CloseEndpoint,
    })
}

pub(super) fn transition_begin_cleanup(
    state: &CrossProcessListenerState,
    command: CrossProcessListenerCommandKind,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    require_listener_phase(state, command, &[CrossProcessListenerPhase::Closing])?;
    applied_listener(state, CrossProcessListenerPhase::Cleaning, ListenerShellAction::PersistCleanup)
}

pub(super) fn transition_complete_cleanup(
    state: &CrossProcessListenerState,
    command: CrossProcessListenerCommandKind,
    cleanup_evidence_ref: &str,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    require_listener_phase(state, command, &[CrossProcessListenerPhase::Cleaning])?;
    let mut issues = Vec::new();
    validate_ref(crate::shared::FieldTag("listener-cleanup-evidence-ref"), cleanup_evidence_ref, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut next = state.clone();
    next.phase = CrossProcessListenerPhase::Closed;
    next.cleanup_evidence_ref = Some(cleanup_evidence_ref.to_string());
    Ok(CrossProcessListenerTransition {
        next,
        action: ListenerShellAction::None,
    })
}

pub(super) fn transition_replace(
    state: &CrossProcessListenerState,
    command: CrossProcessListenerCommandKind,
    replacement_generation: u64,
    cleanup_evidence_ref: &str,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    require_listener_phase(state, command, &[CrossProcessListenerPhase::Closed])?;
    let mut issues = Vec::new();
    validate_ref(crate::shared::FieldTag("replacement-cleanup-evidence-ref"), cleanup_evidence_ref, &mut issues);
    if state.cleanup_evidence_ref.as_deref() != Some(cleanup_evidence_ref) {
        issues.push(CrossProcessTransportIssue::CleanupEvidenceRequired);
    }
    if replacement_generation <= state.identity.generation {
        issues.push(CrossProcessTransportIssue::GenerationDidNotAdvance);
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut next = state.clone();
    next.phase = CrossProcessListenerPhase::Replaced;
    next.terminal_class = Some(ListenerTerminalClass::Replaced);
    debug_assert!(replacement_generation > state.identity.generation);
    debug_assert_eq!(next.phase, CrossProcessListenerPhase::Replaced);
    Ok(CrossProcessListenerTransition {
        next,
        action: ListenerShellAction::FenceReplacement,
    })
}

fn require_listener_phase(
    state: &CrossProcessListenerState,
    command: CrossProcessListenerCommandKind,
    allowed: &[CrossProcessListenerPhase],
) -> Result<(), Vec<CrossProcessTransportIssue>> {
    if allowed.contains(&state.phase) {
        Ok(())
    } else {
        Err(vec![CrossProcessTransportIssue::InvalidListenerTransition {
            from: state.phase,
            command,
        }])
    }
}

fn validate_listener_callback(
    state: &CrossProcessListenerState,
    callback_generation: u64,
) -> Result<(), Vec<CrossProcessTransportIssue>> {
    if callback_generation == state.identity.generation {
        Ok(())
    } else {
        Err(vec![CrossProcessTransportIssue::StaleListenerCallback])
    }
}

fn applied_listener(
    state: &CrossProcessListenerState,
    phase: CrossProcessListenerPhase,
    action: ListenerShellAction,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    let mut next = state.clone();
    next.phase = phase;
    Ok(CrossProcessListenerTransition { next, action })
}
