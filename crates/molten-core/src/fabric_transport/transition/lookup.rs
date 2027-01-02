//! Handle resolution and the shared admission checks of session commands.

use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn scoped_session<'a>(
    state: &'a TransportState,
    id: &ScopedTransportId,
) -> Result<&'a TransportSession, Vec<TransportIssue>> {
    let mut issues = Vec::new();
    validate_scoped_id(id, &mut issues);
    let Some(session) = state.sessions.get(&id.opaque_ref) else {
        issues.push(TransportIssue::UnknownSession);
        return Err(issues);
    };
    if session.id.generation != id.generation {
        issues.push(TransportIssue::WrongGenerationHandle);
    }
    if session.id.service_id != id.service_id {
        issues.push(TransportIssue::HandleServiceMismatch);
    }
    if issues.is_empty() { Ok(session) } else { Err(issues) }
}

pub(super) fn scoped_stream<'a>(
    session: &'a TransportSession,
    id: &ScopedTransportId,
) -> Result<&'a TransportStream, Vec<TransportIssue>> {
    let mut issues = Vec::new();
    validate_scoped_id(id, &mut issues);
    validate_stream_scope(session, id, &mut issues);
    let Some(stream) = session.streams.get(&id.opaque_ref) else {
        issues.push(TransportIssue::UnknownStream);
        return Err(issues);
    };
    if stream.id.generation != id.generation {
        issues.push(TransportIssue::WrongGenerationHandle);
    }
    if stream.id.service_id != id.service_id {
        issues.push(TransportIssue::HandleServiceMismatch);
    }
    if issues.is_empty() { Ok(stream) } else { Err(issues) }
}

pub(super) fn validate_stream_scope(
    session: &TransportSession,
    id: &ScopedTransportId,
    issues: &mut impl VecSink<TransportIssue>,
) {
    if session.id.generation != id.generation {
        issues.push_item(TransportIssue::WrongGenerationHandle);
    }
    if session.id.service_id != id.service_id {
        issues.push_item(TransportIssue::HandleServiceMismatch);
    }
}

pub(super) fn validate_session_active(session: &TransportSession, issues: &mut impl VecSink<TransportIssue>) {
    if session.phase != SessionPhase::Active {
        issues.push_item(TransportIssue::SessionTerminal(session.phase));
    }
}

pub(super) fn validate_send_open(stream: &TransportStream, issues: &mut impl VecSink<TransportIssue>) {
    if stream.direction == StreamDirection::ReceiveOnly {
        issues.push_item(TransportIssue::StreamDirectionUnsupported);
    }
    if matches!(stream.phase, StreamPhase::SendHalfClosed) {
        issues.push_item(TransportIssue::SendDirectionClosed);
    } else if stream.phase.is_terminal() {
        issues.push_item(TransportIssue::StreamTerminal(stream.phase));
    }
}

pub(super) fn validate_receive_open(stream: &TransportStream, issues: &mut impl VecSink<TransportIssue>) {
    if stream.direction == StreamDirection::SendOnly {
        issues.push_item(TransportIssue::StreamDirectionUnsupported);
    }
    if matches!(stream.phase, StreamPhase::ReceiveHalfClosed) {
        issues.push_item(TransportIssue::ReceiveDirectionClosed);
    } else if stream.phase.is_terminal() {
        issues.push_item(TransportIssue::StreamTerminal(stream.phase));
    }
}

pub(super) fn validate_payload(
    step: Step<'_>,
    session: &TransportSession,
    payload: Payload<'_>,
    datagram: bool,
    issues: &mut impl VecSink<TransportIssue>,
) {
    if !crate::fabric::valid_blake3_ref(payload.payload_ref) {
        issues.push_item(TransportIssue::MalformedContentRef("payload-ref"));
    }
    if payload.payload_bytes == 0 {
        issues.push_item(TransportIssue::EmptyPayload);
    }
    validate_payload_bounds(step, session, payload.payload_bytes, datagram, issues);
}

fn validate_payload_bounds(
    step: Step<'_>,
    session: &TransportSession,
    payload_bytes: u64,
    datagram: bool,
    issues: &mut impl VecSink<TransportIssue>,
) {
    let maximum = payload_limit(step, session, datagram);
    if payload_bytes > maximum {
        let issue = if datagram {
            TransportIssue::DatagramLimitExceeded {
                actual: payload_bytes,
                maximum,
            }
        } else {
            TransportIssue::FrameLimitExceeded {
                actual: payload_bytes,
                maximum,
            }
        };
        issues.push_item(issue);
    }
}

fn payload_limit(step: Step<'_>, session: &TransportSession, datagram: bool) -> u64 {
    if datagram {
        return step.profile.limits.max_datagram_bytes;
    }
    let frame_maximum = step
        .state
        .protocols
        .get(&session.alpn)
        .map_or(step.profile.limits.max_frame_bytes, |registered| registered.descriptor.framing.max_frame_bytes);
    step.profile.limits.max_frame_bytes.min(frame_maximum)
}

pub(super) struct DeadlineWindow {
    pub(super) observed_tick: u64,
    pub(super) deadline_tick: u64,
}

pub(super) fn validate_deadline(
    profile: &TransportProfile,
    window: DeadlineWindow,
    issues: &mut impl VecSink<TransportIssue>,
) {
    if window.deadline_tick <= window.observed_tick {
        issues.push_item(TransportIssue::DeadlineExpired);
        return;
    }
    let Some(span) = window.deadline_tick.checked_sub(window.observed_tick) else {
        issues.push_item(TransportIssue::DeadlineExpired);
        return;
    };
    if span > profile.limits.operation_deadline_ticks {
        issues.push_item(TransportIssue::DeadlineTooLarge);
    }
}

pub(super) fn validate_observed_deadline(
    session: &TransportSession,
    observed_tick: u64,
    issues: &mut impl VecSink<TransportIssue>,
) {
    if observed_tick >= session.deadline_tick {
        issues.push_item(TransportIssue::DeadlineExpired);
    }
}

pub(super) struct EventQueueDepth {
    pub(super) queued_events: u64,
    pub(super) queued_bytes: u64,
}

pub(super) fn ensure_event_capacity(
    profile: &TransportProfile,
    depth: EventQueueDepth,
) -> Result<(), Vec<TransportIssue>> {
    let mut issues = Vec::new();
    let next_events = depth.queued_events.checked_add(EVENT_SLOT).ok_or(TransportIssue::CounterOverflow);
    match next_events {
        Ok(next_events) if next_events > profile.limits.max_queued_events => {
            issues.push(TransportIssue::QueueEventLimitExceeded);
        }
        Err(issue) => issues.push(issue),
        Ok(_) => {}
    }
    if depth.queued_bytes > profile.limits.max_queued_bytes {
        issues.push(TransportIssue::QueueByteLimitExceeded);
    }
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}
