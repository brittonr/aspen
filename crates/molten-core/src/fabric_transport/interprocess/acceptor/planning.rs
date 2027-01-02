//! Listener planning and command dispatch.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.fabric_transport.cross_process_listener]
pub fn plan_cross_process_listener(
    profile: &TransportProfile,
    protocol: &ProtocolDescriptor,
    descriptor: &CrossProcessEndpointDescriptor,
    existing: &[CrossProcessListenerState],
) -> Result<CrossProcessListenerState, Vec<CrossProcessTransportIssue>> {
    let mut issues = validate_cross_process_endpoint(profile, protocol, descriptor).err().unwrap_or_default();
    let active_listener_count = existing.iter().filter(|listener| !listener.is_terminal()).count();
    let active_listener_count = match u64::try_from(active_listener_count) {
        Ok(count) => count,
        Err(_) => {
            issues.push(CrossProcessTransportIssue::CounterOverflow);
            0
        }
    };
    if active_listener_count >= profile.limits.max_listeners {
        issues.push(CrossProcessTransportIssue::ListenerLimitExceeded);
    }
    if existing.iter().any(|listener| {
        !listener.is_terminal()
            && listener.identity.alpn == descriptor.alpn
            && listener.identity.service_id == descriptor.service_id
            && listener.identity.generation == descriptor.generation
    }) {
        issues.push(CrossProcessTransportIssue::DuplicateListener);
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert!(active_listener_count < profile.limits.max_listeners);
    debug_assert!(issues.is_empty());
    Ok(CrossProcessListenerState {
        identity: CrossProcessListenerIdentity {
            listener_identity_ref: descriptor.listener_identity_ref.clone(),
            descriptor_ref: descriptor.descriptor_ref.clone(),
            profile_id: descriptor.profile_id.clone(),
            protocol_id: descriptor.protocol_id.clone(),
            alpn: descriptor.alpn.clone(),
            extension_id: descriptor.extension_id.clone(),
            service_id: descriptor.service_id.clone(),
            generation: descriptor.generation,
        },
        phase: CrossProcessListenerPhase::Planned,
        max_sessions: descriptor.resources.max_sessions,
        active_sessions: 0,
        accepted_sessions: 0,
        drain_reason: None,
        terminal_class: None,
        cleanup_evidence_ref: None,
    })
}

// r[impl molten.fabric_transport.cross_process_listener]
pub fn apply_cross_process_listener_command(
    state: &CrossProcessListenerState,
    command: &CrossProcessListenerCommand,
) -> Result<CrossProcessListenerTransition, Vec<CrossProcessTransportIssue>> {
    match command {
        CrossProcessListenerCommand::Start => steps::transition_start(state, command.kind()),
        CrossProcessListenerCommand::MarkReady(readiness) => steps::transition_ready(state, command.kind(), *readiness),
        CrossProcessListenerCommand::AcceptSession { callback_generation } => {
            steps::transition_accept(state, command.kind(), *callback_generation)
        }
        CrossProcessListenerCommand::SessionTerminal { callback_generation } => {
            steps::transition_session_terminal(state, command.kind(), *callback_generation)
        }
        CrossProcessListenerCommand::BeginDrain { reason } => steps::transition_drain(state, command.kind(), *reason),
        CrossProcessListenerCommand::Close => steps::transition_close(state, command.kind()),
        CrossProcessListenerCommand::BeginCleanup => steps::transition_begin_cleanup(state, command.kind()),
        CrossProcessListenerCommand::CompleteCleanup { cleanup_evidence_ref } => {
            steps::transition_complete_cleanup(state, command.kind(), cleanup_evidence_ref)
        }
        CrossProcessListenerCommand::Cancel => steps::transition_forced_drain(
            state,
            command.kind(),
            ListenerDrainReason::Cancellation,
            ListenerTerminalClass::Cancelled,
        ),
        CrossProcessListenerCommand::Fail => steps::transition_forced_drain(
            state,
            command.kind(),
            ListenerDrainReason::AdapterFailure,
            ListenerTerminalClass::Failed,
        ),
        CrossProcessListenerCommand::Replace {
            replacement_generation,
            cleanup_evidence_ref,
        } => steps::transition_replace(state, command.kind(), *replacement_generation, cleanup_evidence_ref),
    }
}
