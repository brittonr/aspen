//! Session planning, command dispatch, and shared transition guards.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.fabric_transport.cross_process_session]
pub fn plan_cross_process_session(
    dial_plan: &EndpointDialPlan,
    session_ref: &str,
    local_role: EndpointParticipantRole,
) -> Result<CrossProcessSessionState, Vec<CrossProcessTransportIssue>> {
    let mut issues = Vec::new();
    validate_ref(crate::shared::FieldTag("cross-process-session-ref"), session_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("cross-process-descriptor-ref"), &dial_plan.descriptor_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("cross-process-peer-context-ref"), &dial_plan.peer_context_ref, &mut issues);
    validate_token(crate::shared::FieldTag("cross-process-session-service"), &dial_plan.service_id, &mut issues);
    if dial_plan.generation == 0 {
        issues.push(CrossProcessTransportIssue::GenerationMismatch);
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert!(dial_plan.generation > 0);
    debug_assert!(issues.is_empty());
    Ok(CrossProcessSessionState {
        identity: CrossProcessSessionIdentity {
            session_ref: session_ref.to_string(),
            descriptor_ref: dial_plan.descriptor_ref.clone(),
            service_id: dial_plan.service_id.clone(),
            generation: dial_plan.generation,
            local_role,
            expected_peer_context_ref: dial_plan.peer_context_ref.clone(),
        },
        phase: CrossProcessSessionPhase::Planned,
        resources: dial_plan.resources.clone(),
        queued_bytes: 0,
        inflight_bytes: 0,
        frames_submitted: 0,
        frames_acknowledged: 0,
        frames_received: 0,
        delivery: DeliveryOutcome::NotAttempted,
        retry: RetryDisposition::NotApplicable,
        automatic_retry_count: NO_AUTOMATIC_RETRIES,
        terminal_class: None,
        cleanup_evidence_ref: None,
    })
}

// r[impl molten.fabric_transport.cross_process_session]
pub fn apply_cross_process_session_command(
    state: &CrossProcessSessionState,
    command: &CrossProcessSessionCommand,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    if state.phase.is_terminal() {
        return Err(vec![CrossProcessTransportIssue::StaleSessionCallback]);
    }
    let result = match command {
        CrossProcessSessionCommand::BeginDial {
            observed_descriptor_ref,
            callback_generation,
        } => steps::transition_begin(
            state,
            command.kind(),
            observed_descriptor_ref,
            *callback_generation,
            steps::Initiation {
                required_role: EndpointParticipantRole::Client,
                action: SessionShellAction::Dial,
            },
        ),
        CrossProcessSessionCommand::BeginAccept {
            observed_descriptor_ref,
            callback_generation,
        } => steps::transition_begin(
            state,
            command.kind(),
            observed_descriptor_ref,
            *callback_generation,
            steps::Initiation {
                required_role: EndpointParticipantRole::Listener,
                action: SessionShellAction::Accept,
            },
        ),
        CrossProcessSessionCommand::Established {
            observed_peer_context_ref,
            callback_generation,
        } => steps::transition_established(state, command.kind(), observed_peer_context_ref, *callback_generation),
        CrossProcessSessionCommand::QueueFrame { .. }
        | CrossProcessSessionCommand::FrameSubmitted { .. }
        | CrossProcessSessionCommand::AcknowledgeFrame { .. }
        | CrossProcessSessionCommand::ReceiveFrame { .. } => apply_frame_command(state, command),
        CrossProcessSessionCommand::BeginDrain => steps::transition_begin_drain(state, command.kind()),
        CrossProcessSessionCommand::Close => steps::transition_close(state, command.kind()),
        CrossProcessSessionCommand::BeginCleanup => steps::transition_begin_cleanup(state, command.kind()),
        CrossProcessSessionCommand::CompleteCleanup { cleanup_evidence_ref } => {
            steps::transition_complete_cleanup(state, command.kind(), cleanup_evidence_ref)
        }
        CrossProcessSessionCommand::Cancel => steps::transition_cancel(state, command.kind()),
        CrossProcessSessionCommand::Fail {
            class,
            delivery_definitive,
        } => steps::transition_fail(state, command.kind(), *class, *delivery_definitive),
    };
    debug_assert!(!state.phase.is_terminal());
    debug_assert!(result.as_ref().is_err_and(|issues| !issues.is_empty()) || result.is_ok());
    result
}

fn apply_frame_command(
    state: &CrossProcessSessionState,
    command: &CrossProcessSessionCommand,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    match command {
        CrossProcessSessionCommand::QueueFrame {
            payload_bytes,
            callback_generation,
        } => steps::transition_queue_frame(state, command.kind(), steps::FrameCallbackMeta {
            payload_bytes: *payload_bytes,
            callback_generation: *callback_generation,
        }),
        CrossProcessSessionCommand::FrameSubmitted {
            payload_bytes,
            callback_generation,
        } => steps::transition_frame_submitted(state, command.kind(), steps::FrameCallbackMeta {
            payload_bytes: *payload_bytes,
            callback_generation: *callback_generation,
        }),
        CrossProcessSessionCommand::AcknowledgeFrame {
            payload_bytes,
            callback_generation,
        } => steps::transition_acknowledged(state, command.kind(), steps::FrameCallbackMeta {
            payload_bytes: *payload_bytes,
            callback_generation: *callback_generation,
        }),
        CrossProcessSessionCommand::ReceiveFrame {
            payload_bytes,
            callback_generation,
        } => steps::transition_receive_frame(state, command.kind(), steps::FrameCallbackMeta {
            payload_bytes: *payload_bytes,
            callback_generation: *callback_generation,
        }),
        CrossProcessSessionCommand::BeginDial { .. }
        | CrossProcessSessionCommand::BeginAccept { .. }
        | CrossProcessSessionCommand::Established { .. }
        | CrossProcessSessionCommand::BeginDrain
        | CrossProcessSessionCommand::Close
        | CrossProcessSessionCommand::BeginCleanup
        | CrossProcessSessionCommand::CompleteCleanup { .. }
        | CrossProcessSessionCommand::Cancel
        | CrossProcessSessionCommand::Fail { .. } => Err(vec![CrossProcessTransportIssue::InvalidSessionTransition {
            from: state.phase,
            command: command.kind(),
        }]),
    }
}
