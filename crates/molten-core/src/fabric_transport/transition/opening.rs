//! Session establishment and stream opening.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Operands of an `OpenSession` command.
pub(super) struct NewSession<'a> {
    pub(super) session_id: &'a ScopedTransportId,
    pub(super) alpn: &'a str,
    pub(super) direction: SessionDirection,
    pub(super) peer: &'a PeerIdentityRefs,
    pub(super) observed_tick: u64,
    pub(super) deadline_tick: u64,
}

pub(super) fn open_session(
    step: Step<'_>,
    request: NewSession<'_>,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let NewSession {
        session_id,
        alpn,
        direction,
        peer,
        observed_tick,
        deadline_tick,
    } = request;
    let mut issues = Vec::new();
    validate_scoped_id(session_id, &mut issues);
    validate_peer(peer, &mut issues);
    let Some(registered) = step.state.protocols.get(alpn) else {
        issues.push(TransportIssue::UnknownProtocol);
        return Err(issues);
    };
    registry::validate_registration_scope(registered, &session_id.service_id, session_id.generation, &mut issues);
    if registered.phase != ProtocolRegistrationPhase::Active {
        issues.push(TransportIssue::ProtocolDraining);
    }
    if step.state.sessions.contains_key(&session_id.opaque_ref) {
        issues.push(TransportIssue::DuplicateHandle);
    }
    let active_sessions = count_active_sessions(step.state)?;
    if active_sessions >= step.profile.limits.max_sessions {
        issues.push(TransportIssue::SessionLimitExceeded);
    }
    lookup::validate_deadline(
        step.profile,
        lookup::DeadlineWindow {
            observed_tick,
            deadline_tick,
        },
        &mut issues,
    );
    if !issues.is_empty() {
        return Err(issues);
    }
    lookup::ensure_event_capacity(step.profile, lookup::EventQueueDepth {
        queued_events: 0,
        queued_bytes: 0,
    })?;

    let protocol_id = registered.descriptor.protocol_id.clone();
    let session = TransportSession {
        id: session_id.clone(),
        protocol_id: protocol_id.clone(),
        alpn: alpn.to_string(),
        direction,
        phase: SessionPhase::Active,
        peer: peer.clone(),
        streams: alloc::collections::BTreeMap::new(),
        queued_events: 0,
        queued_bytes: 0,
        inflight_bytes: 0,
        deadline_tick,
    };
    let mut next = step.state.clone();
    next.sessions.insert(session_id.opaque_ref.clone(), session);
    next.counters.sessions_opened = increment(next.counters.sessions_opened)?;
    let mut opened = event(TransportEventKind::SessionEstablished, step, &protocol_id, EventScope::session(session_id));
    opened.peer = Some(peer.clone());
    debug_assert!(next.sessions.contains_key(&session_id.opaque_ref));
    debug_assert!(active_sessions < step.profile.limits.max_sessions);
    applied(next, opened)
}

pub(super) fn open_stream(
    step: Step<'_>,
    handle: StreamHandle<'_>,
    direction: StreamDirection,
    initial_credit_bytes: u64,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let StreamHandle { session_id, stream_id } = handle;
    let session = lookup::scoped_session(step.state, session_id)?;
    let mut issues = Vec::new();
    validate_scoped_id(stream_id, &mut issues);
    lookup::validate_stream_scope(session, stream_id, &mut issues);
    if session.phase != SessionPhase::Active {
        issues.push(TransportIssue::SessionTerminal(session.phase));
    }
    if session.streams.contains_key(&stream_id.opaque_ref) {
        issues.push(TransportIssue::DuplicateHandle);
    }
    let stream_count = count_open_streams(session)?;
    if stream_count >= step.profile.limits.max_streams_per_session {
        issues.push(TransportIssue::StreamLimitExceeded);
    }
    if initial_credit_bytes > step.profile.limits.max_inflight_bytes {
        issues.push(TransportIssue::CreditOverflow);
    }
    let registration = step.state.protocols.get(&session.alpn).ok_or_else(|| vec![TransportIssue::UnknownProtocol])?;
    let required = match direction {
        StreamDirection::Bidirectional => TransportCapability::BidirectionalStreams,
        StreamDirection::SendOnly | StreamDirection::ReceiveOnly => TransportCapability::UnidirectionalStreams,
    };
    if !registration.descriptor.requested_capabilities.contains(&required) {
        issues.push(TransportIssue::UnsupportedCapability(required));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    lookup::ensure_event_capacity(step.profile, lookup::EventQueueDepth {
        queued_events: session.queued_events,
        queued_bytes: session.queued_bytes,
    })?;

    let protocol_id = session.protocol_id.clone();
    let mut next = step.state.clone();
    let next_session =
        next.sessions.get_mut(&session_id.opaque_ref).ok_or_else(|| vec![TransportIssue::UnknownSession])?;
    next_session.streams.insert(stream_id.opaque_ref.clone(), TransportStream {
        id: stream_id.clone(),
        direction,
        phase: StreamPhase::Open,
        send_credit_bytes: initial_credit_bytes,
        inflight_bytes: 0,
        next_send_sequence: FIRST_SEQUENCE,
        next_receive_sequence: FIRST_SEQUENCE,
    });
    next.counters.streams_opened = increment(next.counters.streams_opened)?;
    debug_assert!(next_session.streams.contains_key(&stream_id.opaque_ref));
    debug_assert!(stream_count < step.profile.limits.max_streams_per_session);
    applied(next, event(TransportEventKind::StreamOpened, step, &protocol_id, EventScope::stream(handle)))
}

fn count_active_sessions(state: &TransportState) -> Result<u64, Vec<TransportIssue>> {
    count(state.sessions.values().filter(|session| !session.phase.is_terminal()).count())
}

fn count_open_streams(session: &TransportSession) -> Result<u64, Vec<TransportIssue>> {
    count(session.streams.values().filter(|stream| !stream.phase.is_terminal()).count())
}
