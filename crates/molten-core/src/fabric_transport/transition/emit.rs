//! Construction of the single event and decision that each applied command emits.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The session, stream, and generation that an emitted event reports.
#[derive(Clone, Copy)]
pub(super) struct EventScope<'a> {
    pub(super) session_id: Option<&'a str>,
    pub(super) stream_id: Option<&'a str>,
    pub(super) generation: u64,
}

impl<'a> EventScope<'a> {
    pub(super) const fn protocol(generation: u64) -> Self {
        Self {
            session_id: None,
            stream_id: None,
            generation,
        }
    }

    pub(super) fn session(id: &'a ScopedTransportId) -> Self {
        Self {
            session_id: Some(&id.opaque_ref),
            stream_id: None,
            generation: id.generation,
        }
    }

    pub(super) fn stream(handle: StreamHandle<'a>) -> Self {
        Self {
            session_id: Some(&handle.session_id.opaque_ref),
            stream_id: Some(&handle.stream_id.opaque_ref),
            generation: handle.session_id.generation,
        }
    }
}

pub(super) fn event(
    kind: TransportEventKind,
    step: Step<'_>,
    protocol_id: &str,
    scope: EventScope<'_>,
) -> TransportEvent {
    TransportEvent {
        kind,
        operation_id: step.operation_id.to_string(),
        protocol_id: protocol_id.to_string(),
        session_id: scope.session_id.map(str::to_string),
        stream_id: scope.stream_id.map(str::to_string),
        generation: scope.generation,
        sequence: None,
        payload_ref: None,
        payload_bytes: 0,
        peer: None,
        failure: None,
        delivery: DeliveryOutcome::NotAttempted,
        retry: RetryDisposition::NotApplicable,
        terminal: false,
    }
}

pub(super) fn applied(next: TransportState, event: TransportEvent) -> Result<TransportTransition, Vec<TransportIssue>> {
    Ok(TransportTransition {
        next,
        decision: TransportTransitionDecision::Applied,
        events: vec![event],
        automatic_retry_count: NO_AUTOMATIC_RETRIES,
    })
}

pub(super) fn backpressured(
    next: TransportState,
    event: TransportEvent,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    Ok(TransportTransition {
        next,
        decision: TransportTransitionDecision::Backpressured,
        events: vec![event],
        automatic_retry_count: NO_AUTOMATIC_RETRIES,
    })
}
