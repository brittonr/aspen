//! Frame submission, receipt, acknowledgement, and send credit.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn send_frame(
    step: Step<'_>,
    handle: StreamHandle<'_>,
    payload: Payload<'_>,
    observed_tick: u64,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let session = lookup::scoped_session(step.state, handle.session_id)?;
    let stream = lookup::scoped_stream(session, handle.stream_id)?;
    let mut issues = Vec::new();
    lookup::validate_payload(step, session, payload, false, &mut issues);
    lookup::validate_session_active(session, &mut issues);
    lookup::validate_send_open(stream, &mut issues);
    lookup::validate_observed_deadline(session, observed_tick, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    lookup::ensure_event_capacity(step.profile, lookup::EventQueueDepth {
        queued_events: session.queued_events,
        queued_bytes: session.queued_bytes,
    })?;

    let payload_bytes = payload.payload_bytes;
    let next_session_inflight = checked_add(ByteAdd {
        current: session.inflight_bytes,
        added: payload_bytes,
    })?;
    let next_stream_inflight = checked_add(ByteAdd {
        current: stream.inflight_bytes,
        added: payload_bytes,
    })?;
    let needs_more_credit = payload_bytes > stream.send_credit_bytes;
    let will_exceed_inflight = next_session_inflight > step.profile.limits.max_inflight_bytes
        || next_stream_inflight > step.profile.limits.max_inflight_bytes;
    if needs_more_credit || will_exceed_inflight {
        let mut blocked =
            event(TransportEventKind::Backpressured, step, &session.protocol_id, EventScope::stream(handle));
        blocked.payload_ref = Some(payload.payload_ref.to_string());
        blocked.payload_bytes = payload_bytes;
        blocked.delivery = DeliveryOutcome::NotAttempted;
        blocked.retry = RetryDisposition::HigherLevelPolicyRequired;
        return backpressured(step.state.clone(), blocked);
    }

    let sequence = stream.next_send_sequence;
    let next_sequence = increment(sequence)?;
    let mut next = step.state.clone();
    let next_session = next
        .sessions
        .get_mut(&handle.session_id.opaque_ref)
        .ok_or_else(|| vec![TransportIssue::UnknownSession])?;
    let next_stream = next_session
        .streams
        .get_mut(&handle.stream_id.opaque_ref)
        .ok_or_else(|| vec![TransportIssue::UnknownStream])?;
    next_stream.send_credit_bytes = next_stream.send_credit_bytes.saturating_sub(payload_bytes);
    next_stream.inflight_bytes = next_stream_inflight;
    next_stream.next_send_sequence = next_sequence;
    next_session.inflight_bytes = next_session_inflight;
    next.counters.frames_submitted = increment(next.counters.frames_submitted)?;
    let mut submitted =
        event(TransportEventKind::FrameSubmitted, step, &session.protocol_id, EventScope::stream(handle));
    submitted.sequence = Some(sequence);
    submitted.payload_ref = Some(payload.payload_ref.to_string());
    submitted.payload_bytes = payload_bytes;
    submitted.delivery = DeliveryOutcome::Pending;
    submitted.retry = RetryDisposition::UnsafeWithoutReconciliation;
    debug_assert!(next_session.inflight_bytes <= step.profile.limits.max_inflight_bytes);
    debug_assert_eq!(submitted.sequence, Some(sequence));
    applied(next, submitted)
}

pub(super) struct FrameTiming {
    pub(super) sequence: u64,
    pub(super) observed_tick: u64,
}

pub(super) fn receive_frame(
    step: Step<'_>,
    handle: StreamHandle<'_>,
    payload: Payload<'_>,
    timing: FrameTiming,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let session = lookup::scoped_session(step.state, handle.session_id)?;
    let stream = lookup::scoped_stream(session, handle.stream_id)?;
    let mut issues = Vec::new();
    lookup::validate_payload(step, session, payload, false, &mut issues);
    lookup::validate_session_active(session, &mut issues);
    lookup::validate_receive_open(stream, &mut issues);
    lookup::validate_observed_deadline(session, timing.observed_tick, &mut issues);
    if timing.sequence != stream.next_receive_sequence {
        issues.push(TransportIssue::SequenceMismatch {
            expected: stream.next_receive_sequence,
            actual: timing.sequence,
        });
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    lookup::ensure_event_capacity(step.profile, lookup::EventQueueDepth {
        queued_events: session.queued_events,
        queued_bytes: session.queued_bytes,
    })?;

    let next_sequence = increment(timing.sequence)?;
    let mut next = step.state.clone();
    let next_session = next
        .sessions
        .get_mut(&handle.session_id.opaque_ref)
        .ok_or_else(|| vec![TransportIssue::UnknownSession])?;
    let next_stream = next_session
        .streams
        .get_mut(&handle.stream_id.opaque_ref)
        .ok_or_else(|| vec![TransportIssue::UnknownStream])?;
    next_stream.next_receive_sequence = next_sequence;
    next.counters.frames_received = increment(next.counters.frames_received)?;
    let mut received = event(TransportEventKind::FrameReceived, step, &session.protocol_id, EventScope::stream(handle));
    received.sequence = Some(timing.sequence);
    received.payload_ref = Some(payload.payload_ref.to_string());
    received.payload_bytes = payload.payload_bytes;
    received.delivery = DeliveryOutcome::Delivered;
    debug_assert_eq!(next_stream.next_receive_sequence, next_sequence);
    debug_assert_eq!(received.sequence, Some(timing.sequence));
    applied(next, received)
}

pub(super) fn acknowledge_frame(
    step: Step<'_>,
    handle: StreamHandle<'_>,
    payload_bytes: u64,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let session = lookup::scoped_session(step.state, handle.session_id)?;
    let stream = lookup::scoped_stream(session, handle.stream_id)?;
    let mut issues = Vec::new();
    if payload_bytes == 0 || payload_bytes > stream.inflight_bytes || payload_bytes > session.inflight_bytes {
        issues.push(TransportIssue::InvalidAcknowledgement);
    }
    let next_credit = stream
        .send_credit_bytes
        .checked_add(payload_bytes)
        .ok_or_else(|| vec![TransportIssue::CreditOverflow])?;
    if next_credit > step.profile.limits.max_inflight_bytes {
        issues.push(TransportIssue::CreditOverflow);
    }
    if !issues.is_empty() {
        return Err(issues);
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
    next_stream.inflight_bytes = next_stream.inflight_bytes.saturating_sub(payload_bytes);
    next_stream.send_credit_bytes = next_credit;
    next_session.inflight_bytes = next_session.inflight_bytes.saturating_sub(payload_bytes);
    let mut acknowledged =
        event(TransportEventKind::FrameAcknowledged, step, &session.protocol_id, EventScope::stream(handle));
    acknowledged.payload_bytes = payload_bytes;
    acknowledged.delivery = DeliveryOutcome::Delivered;
    debug_assert!(next_stream.send_credit_bytes <= step.profile.limits.max_inflight_bytes);
    debug_assert_eq!(acknowledged.payload_bytes, payload_bytes);
    applied(next, acknowledged)
}

pub(super) fn grant_credit(
    step: Step<'_>,
    handle: StreamHandle<'_>,
    credit_bytes: u64,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let session = lookup::scoped_session(step.state, handle.session_id)?;
    let stream = lookup::scoped_stream(session, handle.stream_id)?;
    let next_credit = stream
        .send_credit_bytes
        .checked_add(credit_bytes)
        .ok_or_else(|| vec![TransportIssue::CreditOverflow])?;
    if next_credit > step.profile.limits.max_inflight_bytes {
        return Err(vec![TransportIssue::CreditOverflow]);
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
    next_stream.send_credit_bytes = next_credit;
    let mut granted = event(TransportEventKind::CreditGranted, step, &session.protocol_id, EventScope::stream(handle));
    granted.payload_bytes = credit_bytes;
    debug_assert!(next_stream.send_credit_bytes <= step.profile.limits.max_inflight_bytes);
    debug_assert_eq!(granted.payload_bytes, credit_bytes);
    applied(next, granted)
}
