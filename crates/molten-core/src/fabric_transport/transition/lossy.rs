//! Optional unreliable datagrams and their explicit terminal outcomes.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn send_datagram(
    step: Step<'_>,
    session_id: &ScopedTransportId,
    payload: Payload<'_>,
    observed_tick: u64,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let session = lookup::scoped_session(step.state, session_id)?;
    let mut issues = Vec::new();
    lookup::validate_payload(step, session, payload, true, &mut issues);
    lookup::validate_session_active(session, &mut issues);
    lookup::validate_observed_deadline(session, observed_tick, &mut issues);
    if !step.profile.capabilities.contains(&TransportCapability::Datagrams) {
        issues.push(TransportIssue::UnsupportedCapability(TransportCapability::Datagrams));
    }
    let registration = step.state.protocols.get(&session.alpn).ok_or_else(|| vec![TransportIssue::UnknownProtocol])?;
    if !registration.descriptor.requested_capabilities.contains(&TransportCapability::Datagrams) {
        issues.push(TransportIssue::UnsupportedCapability(TransportCapability::Datagrams));
    }
    let next_inflight = checked_add(ByteAdd {
        current: session.inflight_bytes,
        added: payload.payload_bytes,
    })?;
    if next_inflight > step.profile.limits.max_inflight_bytes {
        issues.push(TransportIssue::InflightByteLimitExceeded);
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut next = step.state.clone();
    let next_session =
        next.sessions.get_mut(&session_id.opaque_ref).ok_or_else(|| vec![TransportIssue::UnknownSession])?;
    next_session.inflight_bytes = next_inflight;
    next.counters.datagrams_submitted = increment(next.counters.datagrams_submitted)?;
    let mut submitted =
        event(TransportEventKind::DatagramSubmitted, step, &session.protocol_id, EventScope::session(session_id));
    submitted.payload_ref = Some(payload.payload_ref.to_string());
    submitted.payload_bytes = payload.payload_bytes;
    submitted.delivery = DeliveryOutcome::Pending;
    submitted.retry = RetryDisposition::UnsafeWithoutReconciliation;
    debug_assert!(next_session.inflight_bytes <= step.profile.limits.max_inflight_bytes);
    debug_assert_eq!(submitted.delivery, DeliveryOutcome::Pending);
    applied(next, submitted)
}

pub(super) fn complete_datagram(
    step: Step<'_>,
    session_id: &ScopedTransportId,
    payload_bytes: u64,
    delivered: bool,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let session = lookup::scoped_session(step.state, session_id)?;
    if payload_bytes == 0 || payload_bytes > session.inflight_bytes {
        return Err(vec![TransportIssue::InvalidAcknowledgement]);
    }
    let mut next = step.state.clone();
    let next_session =
        next.sessions.get_mut(&session_id.opaque_ref).ok_or_else(|| vec![TransportIssue::UnknownSession])?;
    next_session.inflight_bytes = next_session.inflight_bytes.saturating_sub(payload_bytes);
    let mut completed =
        event(TransportEventKind::DatagramCompleted, step, &session.protocol_id, EventScope::session(session_id));
    completed.payload_bytes = payload_bytes;
    completed.delivery = if delivered {
        DeliveryOutcome::Delivered
    } else {
        DeliveryOutcome::NotDelivered
    };
    completed.retry = if delivered {
        RetryDisposition::NotApplicable
    } else {
        RetryDisposition::HigherLevelPolicyRequired
    };
    completed.terminal = true;
    debug_assert!(payload_bytes > 0 && payload_bytes <= session.inflight_bytes);
    debug_assert!(completed.terminal);
    applied(next, completed)
}
