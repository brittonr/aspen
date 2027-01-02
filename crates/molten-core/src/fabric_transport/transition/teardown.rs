//! Half-close, close, cancellation, and failure of sessions and streams.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn half_close_stream(
    step: Step<'_>,
    handle: StreamHandle<'_>,
    send_direction: bool,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let session = lookup::scoped_session(step.state, handle.session_id)?;
    let stream = lookup::scoped_stream(session, handle.stream_id)?;
    if stream.phase.is_terminal() {
        return Err(vec![TransportIssue::StreamTerminal(stream.phase)]);
    }
    let next_phase = match (stream.phase, send_direction) {
        (StreamPhase::Open, true) => StreamPhase::SendHalfClosed,
        (StreamPhase::Open, false) => StreamPhase::ReceiveHalfClosed,
        (StreamPhase::ReceiveHalfClosed, true) | (StreamPhase::SendHalfClosed, false) => StreamPhase::Closed,
        (StreamPhase::SendHalfClosed, true) => return Err(vec![TransportIssue::SendDirectionClosed]),
        (StreamPhase::ReceiveHalfClosed, false) => return Err(vec![TransportIssue::ReceiveDirectionClosed]),
        (StreamPhase::Closed | StreamPhase::Reset | StreamPhase::Cancelled, _) => {
            return Err(vec![TransportIssue::StreamTerminal(stream.phase)]);
        }
    };
    let is_terminal = next_phase.is_terminal();
    let mut next = step.state.clone();
    let next_session = next
        .sessions
        .get_mut(&handle.session_id.opaque_ref)
        .ok_or_else(|| vec![TransportIssue::UnknownSession])?;
    let next_stream = next_session
        .streams
        .get_mut(&handle.stream_id.opaque_ref)
        .ok_or_else(|| vec![TransportIssue::UnknownStream])?;
    next_stream.phase = next_phase;
    let kind = if is_terminal {
        TransportEventKind::StreamClosed
    } else {
        TransportEventKind::StreamHalfClosed
    };
    let mut half_closed = event(kind, step, &session.protocol_id, EventScope::stream(handle));
    half_closed.terminal = is_terminal;
    debug_assert_eq!(next_stream.phase, next_phase);
    debug_assert_eq!(half_closed.terminal, is_terminal);
    applied(next, half_closed)
}

pub(super) fn close_stream(
    step: Step<'_>,
    handle: StreamHandle<'_>,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let session = lookup::scoped_session(step.state, handle.session_id)?;
    let stream = lookup::scoped_stream(session, handle.stream_id)?;
    if stream.phase.is_terminal() {
        return Err(vec![TransportIssue::StreamTerminal(stream.phase)]);
    }
    let mut next = step.state.clone();
    let next_session = next
        .sessions
        .get_mut(&handle.session_id.opaque_ref)
        .ok_or_else(|| vec![TransportIssue::UnknownSession])?;
    let next_stream = next_session
        .streams
        .get_mut(&handle.stream_id.opaque_ref)
        .ok_or_else(|| vec![TransportIssue::UnknownStream])?;
    next_stream.phase = StreamPhase::Closed;
    let mut closed = event(TransportEventKind::StreamClosed, step, &session.protocol_id, EventScope::stream(handle));
    closed.terminal = true;
    debug_assert_eq!(next_stream.phase, StreamPhase::Closed);
    debug_assert!(closed.terminal);
    applied(next, closed)
}

pub(super) fn close_session(
    step: Step<'_>,
    session_id: &ScopedTransportId,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let session = lookup::scoped_session(step.state, session_id)?;
    if session.phase.is_terminal() {
        return Err(vec![TransportIssue::SessionTerminal(session.phase)]);
    }
    let mut next = step.state.clone();
    let next_session =
        next.sessions.get_mut(&session_id.opaque_ref).ok_or_else(|| vec![TransportIssue::UnknownSession])?;
    next_session.phase = SessionPhase::Closed;
    for stream in next_session.streams.values_mut() {
        if !stream.phase.is_terminal() {
            stream.phase = StreamPhase::Closed;
        }
    }
    let mut closed =
        event(TransportEventKind::SessionClosed, step, &session.protocol_id, EventScope::session(session_id));
    closed.terminal = true;
    applied(next, closed)
}

pub(super) fn cancel(step: Step<'_>, target: &CancelTarget) -> Result<TransportTransition, Vec<TransportIssue>> {
    let (session_id, stream_id) = match target {
        CancelTarget::Session(session_id) => (session_id, None),
        CancelTarget::Stream { session_id, stream_id } => (session_id, Some(stream_id)),
    };
    let session = lookup::scoped_session(step.state, session_id)?;
    if let Some(stream_id) = stream_id {
        let stream = lookup::scoped_stream(session, stream_id)?;
        if stream.phase.is_terminal() {
            return Err(vec![TransportIssue::StreamTerminal(stream.phase)]);
        }
    } else if session.phase.is_terminal() {
        return Err(vec![TransportIssue::SessionTerminal(session.phase)]);
    }

    let mut next = step.state.clone();
    let next_session =
        next.sessions.get_mut(&session_id.opaque_ref).ok_or_else(|| vec![TransportIssue::UnknownSession])?;
    if let Some(stream_id) = stream_id {
        let next_stream = next_session
            .streams
            .get_mut(&stream_id.opaque_ref)
            .ok_or_else(|| vec![TransportIssue::UnknownStream])?;
        next_stream.phase = StreamPhase::Cancelled;
    } else {
        next_session.phase = SessionPhase::Cancelled;
        for stream in next_session.streams.values_mut() {
            if !stream.phase.is_terminal() {
                stream.phase = StreamPhase::Cancelled;
            }
        }
    }
    next.counters.cancellations = increment(next.counters.cancellations)?;
    let scope = EventScope {
        stream_id: stream_id.map(|id| id.opaque_ref.as_str()),
        ..EventScope::session(session_id)
    };
    let mut cancelled = event(TransportEventKind::Cancelled, step, &session.protocol_id, scope);
    cancelled.failure = Some(TransportFailureClass::Cancellation);
    cancelled.delivery = if session.inflight_bytes == 0 {
        DeliveryOutcome::NotAttempted
    } else {
        DeliveryOutcome::Uncertain
    };
    cancelled.retry = if cancelled.delivery == DeliveryOutcome::Uncertain {
        RetryDisposition::UnsafeWithoutReconciliation
    } else {
        RetryDisposition::HigherLevelPolicyRequired
    };
    cancelled.terminal = true;
    debug_assert!(cancelled.terminal);
    debug_assert_eq!(cancelled.failure, Some(TransportFailureClass::Cancellation));
    applied(next, cancelled)
}

pub(super) fn fail_session(
    step: Step<'_>,
    session_id: &ScopedTransportId,
    class: TransportFailureClass,
    delivery_definitive: bool,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let session = lookup::scoped_session(step.state, session_id)?;
    if session.phase.is_terminal() {
        return Err(vec![TransportIssue::SessionTerminal(session.phase)]);
    }
    let delivery = if delivery_definitive {
        DeliveryOutcome::NotDelivered
    } else if session.inflight_bytes > 0 {
        DeliveryOutcome::Uncertain
    } else {
        DeliveryOutcome::NotAttempted
    };
    let retry = if delivery == DeliveryOutcome::Uncertain {
        RetryDisposition::UnsafeWithoutReconciliation
    } else {
        RetryDisposition::HigherLevelPolicyRequired
    };
    let mut next = step.state.clone();
    let next_session =
        next.sessions.get_mut(&session_id.opaque_ref).ok_or_else(|| vec![TransportIssue::UnknownSession])?;
    next_session.phase = SessionPhase::Failed;
    for stream in next_session.streams.values_mut() {
        if !stream.phase.is_terminal() {
            stream.phase = StreamPhase::Reset;
        }
    }
    next.counters.failures = increment(next.counters.failures)?;
    let mut failed = event(TransportEventKind::Failed, step, &session.protocol_id, EventScope::session(session_id));
    failed.failure = Some(class);
    failed.delivery = delivery;
    failed.retry = retry;
    failed.terminal = true;
    debug_assert_eq!(next_session.phase, SessionPhase::Failed);
    debug_assert!(failed.terminal);
    applied(next, failed)
}
