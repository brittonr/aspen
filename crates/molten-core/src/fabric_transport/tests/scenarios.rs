//! Flow-control, failure, datagram, validation, and drain regressions.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.fabric_transport.session_streams]
// r[verify molten.fabric_transport.flow_control]
#[test]
fn bounded_stream_reports_backpressure_then_progresses_through_explicit_credit_and_ack() {
    let profile = profile(TransportAdapterKind::DeterministicSimulation, false);
    let descriptor = descriptor(GENERATION_ONE, false);
    let state = stream_state(&profile, &descriptor, 0);
    let send = TransportCommand::SendFrame {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(SESSION_REF, GENERATION_ONE),
        stream_id: scoped_id(STREAM_REF, GENERATION_ONE),
        payload_ref: PAYLOAD_REF.to_string(),
        payload_bytes: FRAME_BYTES,
        observed_tick: INITIAL_TICK,
    };
    let blocked = apply_transport_command(&profile, &state, &send).expect("backpressure is an explicit event");
    assert_eq!(blocked.decision, TransportTransitionDecision::Backpressured);
    assert_eq!(blocked.events[0].kind, TransportEventKind::Backpressured);
    assert_eq!(blocked.next, state);

    let credited = apply_transport_command(&profile, &state, &TransportCommand::GrantCredit {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(SESSION_REF, GENERATION_ONE),
        stream_id: scoped_id(STREAM_REF, GENERATION_ONE),
        credit_bytes: INITIAL_CREDIT,
    })
    .expect("grant credit");
    let submitted = apply_transport_command(&profile, &credited.next, &send).expect("submit frame");
    assert_eq!(submitted.events[0].delivery, DeliveryOutcome::Pending);
    assert_eq!(submitted.automatic_retry_count, 0);

    let acknowledged = apply_transport_command(&profile, &submitted.next, &TransportCommand::AcknowledgeFrame {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(SESSION_REF, GENERATION_ONE),
        stream_id: scoped_id(STREAM_REF, GENERATION_ONE),
        payload_bytes: FRAME_BYTES,
    })
    .expect("acknowledge frame");
    assert_eq!(acknowledged.events[0].delivery, DeliveryOutcome::Delivered);
    assert_eq!(acknowledged.next.sessions[SESSION_REF].inflight_bytes, 0);
}

// r[verify molten.fabric_transport.failure_semantics]
#[test]
fn disconnect_after_submission_is_uncertain_and_never_retried_implicitly() {
    let profile = profile(TransportAdapterKind::DeterministicSimulation, false);
    let descriptor = descriptor(GENERATION_ONE, false);
    let state = stream_state(&profile, &descriptor, INITIAL_CREDIT);
    let submitted = apply_transport_command(&profile, &state, &TransportCommand::SendFrame {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(SESSION_REF, GENERATION_ONE),
        stream_id: scoped_id(STREAM_REF, GENERATION_ONE),
        payload_ref: PAYLOAD_REF.to_string(),
        payload_bytes: FRAME_BYTES,
        observed_tick: INITIAL_TICK,
    })
    .expect("submit frame");
    let failed = apply_transport_command(&profile, &submitted.next, &TransportCommand::FailSession {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(SESSION_REF, GENERATION_ONE),
        class: TransportFailureClass::Disconnect,
        delivery_definitive: false,
    })
    .expect("classify disconnect");
    assert_eq!(failed.events[0].delivery, DeliveryOutcome::Uncertain);
    assert_eq!(failed.events[0].retry, RetryDisposition::UnsafeWithoutReconciliation);
    assert_eq!(failed.automatic_retry_count, 0);
}

// r[verify molten.fabric_transport.session_streams]
// r[verify molten.fabric_transport.failure_semantics]
#[test]
fn optional_datagram_has_an_explicit_terminal_outcome_and_releases_inflight_bytes() {
    let profile = profile(TransportAdapterKind::DeterministicSimulation, true);
    let descriptor = descriptor(GENERATION_ONE, true);
    let state = session_state(&profile, &descriptor);
    let submitted = apply_transport_command(&profile, &state, &TransportCommand::SendDatagram {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(SESSION_REF, GENERATION_ONE),
        payload_ref: PAYLOAD_REF.to_string(),
        payload_bytes: FRAME_BYTES,
        observed_tick: INITIAL_TICK,
    })
    .expect("submit datagram");
    assert_eq!(submitted.events[0].kind, TransportEventKind::DatagramSubmitted);
    assert_eq!(submitted.events[0].delivery, DeliveryOutcome::Pending);

    let invalid = apply_transport_command(&profile, &submitted.next, &TransportCommand::CompleteDatagram {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(SESSION_REF, GENERATION_ONE),
        payload_bytes: FRAME_LIMIT,
        delivered: false,
    })
    .expect_err("invalid datagram completion must deny");
    assert!(invalid.contains(&TransportIssue::InvalidAcknowledgement));

    let completed = apply_transport_command(&profile, &submitted.next, &TransportCommand::CompleteDatagram {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(SESSION_REF, GENERATION_ONE),
        payload_bytes: FRAME_BYTES,
        delivered: true,
    })
    .expect("complete datagram");
    assert_eq!(completed.events[0].kind, TransportEventKind::DatagramCompleted);
    assert_eq!(completed.events[0].delivery, DeliveryOutcome::Delivered);
    assert!(completed.events[0].terminal);
    assert_eq!(completed.next.sessions[SESSION_REF].inflight_bytes, 0);
}

// r[verify molten.fabric_transport.port_contract]
// r[verify molten.fabric_transport.flow_control]
#[test]
fn malformed_oversized_unknown_and_unsupported_inputs_fail_before_delivery() {
    let profile = profile(TransportAdapterKind::DeterministicSimulation, false);
    let mismatch = validate_outer_frame(
        &profile,
        OuterFrameRefs {
            declared_ref: PAYLOAD_REF,
            actual_ref: ACTUAL_REF,
        },
        FRAME_BYTES,
    )
    .expect_err("payload mismatch must deny");
    assert!(mismatch.contains(&TransportIssue::PayloadRefMismatch));

    let oversized = validate_outer_frame(
        &profile,
        OuterFrameRefs {
            declared_ref: PAYLOAD_REF,
            actual_ref: PAYLOAD_REF,
        },
        OVERSIZED_FRAME_BYTES,
    )
    .expect_err("oversized frame must deny");
    assert!(oversized.iter().any(|issue| matches!(issue, TransportIssue::FrameLimitExceeded { .. })));

    let descriptor = descriptor(GENERATION_ONE, false);
    let state = session_state(&profile, &descriptor);
    let unknown_stream = apply_transport_command(&profile, &state, &TransportCommand::ReceiveFrame {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(SESSION_REF, GENERATION_ONE),
        stream_id: scoped_id(STREAM_REF, GENERATION_ONE),
        payload_ref: PAYLOAD_REF.to_string(),
        payload_bytes: FRAME_BYTES,
        sequence: 0,
        observed_tick: INITIAL_TICK,
    })
    .expect_err("unknown stream event must deny");
    assert!(unknown_stream.contains(&TransportIssue::UnknownStream));

    let datagram = apply_transport_command(&profile, &state, &TransportCommand::SendDatagram {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(SESSION_REF, GENERATION_ONE),
        payload_ref: PAYLOAD_REF.to_string(),
        payload_bytes: FRAME_BYTES,
        observed_tick: INITIAL_TICK,
    })
    .expect_err("unsupported datagram must deny");
    assert!(datagram.contains(&TransportIssue::UnsupportedCapability(TransportCapability::Datagrams)));
}

// r[verify molten.fabric_transport.protocol_registration]
// r[verify molten.fabric_transport.final_validation]
#[test]
fn drain_stops_new_sessions_and_cleanup_waits_for_terminal_sessions() {
    let profile = profile(TransportAdapterKind::DeterministicSimulation, false);
    let descriptor = descriptor(GENERATION_ONE, false);
    let state = session_state(&profile, &descriptor);
    let draining = apply_transport_command(&profile, &state, &TransportCommand::BeginDrain {
        operation_id: OPERATION_REF.to_string(),
        alpn: descriptor.alpn.clone(),
        service_id: descriptor.service_id.clone(),
        generation: GENERATION_ONE,
    })
    .expect("begin drain");

    let denied = apply_transport_command(&profile, &draining.next, &TransportCommand::OpenSession {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(STREAM_REF, GENERATION_ONE),
        alpn: descriptor.alpn.clone(),
        direction: SessionDirection::Inbound,
        peer: admitted_peer(),
        observed_tick: INITIAL_TICK,
        deadline_tick: DEADLINE_TICK,
    })
    .expect_err("draining listener must refuse new session");
    assert!(denied.contains(&TransportIssue::ProtocolDraining));

    let premature = apply_transport_command(&profile, &draining.next, &TransportCommand::CleanupListener {
        operation_id: OPERATION_REF.to_string(),
        alpn: descriptor.alpn.clone(),
        service_id: descriptor.service_id.clone(),
        generation: GENERATION_ONE,
        cleanup_evidence_ref: CLEANUP_REF.to_string(),
    })
    .expect_err("active session blocks cleanup");
    assert!(premature.contains(&TransportIssue::ActiveSessionsRemain));

    let closed = apply_transport_command(&profile, &draining.next, &TransportCommand::CloseSession {
        operation_id: OPERATION_REF.to_string(),
        session_id: scoped_id(SESSION_REF, GENERATION_ONE),
    })
    .expect("close draining session");
    let cleaned = apply_transport_command(&profile, &closed.next, &TransportCommand::CleanupListener {
        operation_id: OPERATION_REF.to_string(),
        alpn: descriptor.alpn.clone(),
        service_id: descriptor.service_id,
        generation: GENERATION_ONE,
        cleanup_evidence_ref: CLEANUP_REF.to_string(),
    })
    .expect("cleanup listener");
    assert!(!cleaned.next.protocols.contains_key(&descriptor.alpn));
}
