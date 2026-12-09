//! Listener and session lifecycle regressions.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.fabric_transport.cross_process_listener]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn listener_publication_is_atomic_and_revocation_stops_accepts() {
    let planned = planned_listener();
    let publication = plan_endpoint_export(EndpointExportInput {
        profile: &profile(),
        protocol: &protocol(),
        descriptor: &descriptor(),
        listener: &planned,
        admission: EndpointAdmissionState::fully_active(),
        observed_tick: OBSERVED_TICK,
    })
    .expect_err("publication before readiness must deny");
    assert!(publication.contains(&CrossProcessTransportIssue::ListenerNotReady));

    let starting = apply_cross_process_listener_command(&planned, &CrossProcessListenerCommand::Start)
        .expect("start listener")
        .next;
    let mut incomplete = ListenerReadinessObservation::fully_ready();
    incomplete.exact_alpn_active = false;
    let issues = apply_cross_process_listener_command(&starting, &CrossProcessListenerCommand::MarkReady(incomplete))
        .expect_err("incomplete readiness must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::ListenerReadinessIncomplete));

    let ready = ready_listener();
    let accepted = apply_cross_process_listener_command(&ready, &CrossProcessListenerCommand::AcceptSession {
        callback_generation: GENERATION,
    })
    .expect("accept session")
    .next;
    let draining = apply_cross_process_listener_command(&accepted, &CrossProcessListenerCommand::BeginDrain {
        reason: ListenerDrainReason::RegistrationRevoked,
    })
    .expect("begin revoked drain")
    .next;
    assert_eq!(draining.phase, CrossProcessListenerPhase::Draining);
    assert_eq!(draining.terminal_class, Some(ListenerTerminalClass::Revoked));
    let issues = apply_cross_process_listener_command(&draining, &CrossProcessListenerCommand::AcceptSession {
        callback_generation: GENERATION,
    })
    .expect_err("draining listener must stop accepts");
    assert!(
        issues
            .iter()
            .any(|issue| matches!(issue, CrossProcessTransportIssue::InvalidListenerTransition { .. }))
    );
}

// r[verify molten.fabric_transport.cross_process_listener]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn listener_fences_stale_callbacks_duplicate_owners_and_unclean_replacement() {
    let ready = ready_listener();
    let issues = apply_cross_process_listener_command(&ready, &CrossProcessListenerCommand::AcceptSession {
        callback_generation: STALE_GENERATION,
    })
    .expect_err("stale accept must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::StaleListenerCallback));

    let issues = plan_cross_process_listener(&profile(), &protocol(), &descriptor(), std::slice::from_ref(&ready))
        .expect_err("duplicate listener must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::DuplicateListener));

    let closing = apply_cross_process_listener_command(&ready, &CrossProcessListenerCommand::Close)
        .expect("close listener")
        .next;
    let cleaning = apply_cross_process_listener_command(&closing, &CrossProcessListenerCommand::BeginCleanup)
        .expect("begin cleanup")
        .next;
    let closed = apply_cross_process_listener_command(&cleaning, &CrossProcessListenerCommand::CompleteCleanup {
        cleanup_evidence_ref: CLEANUP_REF.to_string(),
    })
    .expect("complete cleanup")
    .next;
    let issues = apply_cross_process_listener_command(&closed, &CrossProcessListenerCommand::Replace {
        replacement_generation: REPLACEMENT_GENERATION,
        cleanup_evidence_ref: DESCRIPTOR_REF.to_string(),
    })
    .expect_err("replacement without matching cleanup must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::CleanupEvidenceRequired));
    let replaced = apply_cross_process_listener_command(&closed, &CrossProcessListenerCommand::Replace {
        replacement_generation: REPLACEMENT_GENERATION,
        cleanup_evidence_ref: CLEANUP_REF.to_string(),
    })
    .expect("replace listener")
    .next;
    assert_eq!(replaced.phase, CrossProcessListenerPhase::Replaced);
}

// r[verify molten.fabric_transport.cross_process_session]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn session_accounts_queue_submission_acknowledgement_and_cleanup() {
    let active = active_session();
    let queued = apply_cross_process_session_command(&active, &CrossProcessSessionCommand::QueueFrame {
        payload_bytes: FRAME_BYTES,
        callback_generation: GENERATION,
    })
    .expect("queue frame")
    .next;
    assert_eq!(queued.queued_bytes, FRAME_BYTES);
    let submitted = apply_cross_process_session_command(&queued, &CrossProcessSessionCommand::FrameSubmitted {
        payload_bytes: FRAME_BYTES,
        callback_generation: GENERATION,
    })
    .expect("submit frame")
    .next;
    assert_eq!(submitted.inflight_bytes, FRAME_BYTES);
    assert_eq!(submitted.delivery, DeliveryOutcome::Pending);
    let acknowledged = apply_cross_process_session_command(&submitted, &CrossProcessSessionCommand::AcknowledgeFrame {
        payload_bytes: FRAME_BYTES,
        callback_generation: GENERATION,
    })
    .expect("acknowledge frame")
    .next;
    assert_eq!(acknowledged.inflight_bytes, 0);
    assert_eq!(acknowledged.delivery, DeliveryOutcome::Delivered);
    assert_eq!(acknowledged.automatic_retry_count, 0);

    let closing = apply_cross_process_session_command(&acknowledged, &CrossProcessSessionCommand::Close)
        .expect("close session")
        .next;
    let cleaning = apply_cross_process_session_command(&closing, &CrossProcessSessionCommand::BeginCleanup)
        .expect("begin session cleanup")
        .next;
    let closed = apply_cross_process_session_command(&cleaning, &CrossProcessSessionCommand::CompleteCleanup {
        cleanup_evidence_ref: CLEANUP_REF.to_string(),
    })
    .expect("complete session cleanup")
    .next;
    assert!(closed.phase.is_terminal());
    let issues = apply_cross_process_session_command(&closed, &CrossProcessSessionCommand::Cancel)
        .expect_err("terminal callback must deny");
    assert_eq!(issues, vec![CrossProcessTransportIssue::StaleSessionCallback]);
}

// r[verify molten.fabric_transport.cross_process_session]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn session_role_binding_denies_client_accept_and_listener_dial_substitution() {
    let client = plan_cross_process_session(&dial_plan(), SESSION_REF, EndpointParticipantRole::Client)
        .expect("client session plan");
    let issues = apply_cross_process_session_command(&client, &CrossProcessSessionCommand::BeginAccept {
        observed_descriptor_ref: DESCRIPTOR_REF.to_string(),
        callback_generation: GENERATION,
    })
    .expect_err("client role cannot accept");
    assert!(issues.contains(&CrossProcessTransportIssue::ParticipantRoleMismatch));

    let listener = plan_cross_process_session(&dial_plan(), SESSION_REF, EndpointParticipantRole::Listener)
        .expect("listener session plan");
    let issues = apply_cross_process_session_command(&listener, &CrossProcessSessionCommand::BeginDial {
        observed_descriptor_ref: DESCRIPTOR_REF.to_string(),
        callback_generation: GENERATION,
    })
    .expect_err("listener role cannot dial");
    assert!(issues.contains(&CrossProcessTransportIssue::ParticipantRoleMismatch));
}

// r[verify molten.fabric_transport.cross_process_session]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn session_denies_stale_oversized_and_misaccounted_frames_and_preserves_uncertainty() {
    let active = active_session();
    let issues = apply_cross_process_session_command(&active, &CrossProcessSessionCommand::QueueFrame {
        payload_bytes: OVERSIZED_FRAME_BYTES,
        callback_generation: GENERATION,
    })
    .expect_err("oversized frame must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::SessionFrameLimitExceeded));

    let issues = apply_cross_process_session_command(&active, &CrossProcessSessionCommand::QueueFrame {
        payload_bytes: FRAME_BYTES,
        callback_generation: STALE_GENERATION,
    })
    .expect_err("stale frame callback must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::StaleSessionCallback));

    let queued = apply_cross_process_session_command(&active, &CrossProcessSessionCommand::QueueFrame {
        payload_bytes: FRAME_BYTES,
        callback_generation: GENERATION,
    })
    .expect("queue frame")
    .next;
    let issues = apply_cross_process_session_command(&queued, &CrossProcessSessionCommand::FrameSubmitted {
        payload_bytes: FRAME_BYTES + 1,
        callback_generation: GENERATION,
    })
    .expect_err("partial accounting mismatch must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::SessionAccountingMismatch));

    let submitted = apply_cross_process_session_command(&queued, &CrossProcessSessionCommand::FrameSubmitted {
        payload_bytes: FRAME_BYTES,
        callback_generation: GENERATION,
    })
    .expect("submit frame")
    .next;
    let failed = apply_cross_process_session_command(&submitted, &CrossProcessSessionCommand::Fail {
        class: SessionTerminalClass::Disconnect,
        delivery_definitive: false,
    })
    .expect("classify disconnect")
    .next;
    assert_eq!(failed.delivery, DeliveryOutcome::Uncertain);
    assert_eq!(failed.retry, RetryDisposition::UnsafeWithoutReconciliation);
    assert_eq!(failed.automatic_retry_count, 0);
}
