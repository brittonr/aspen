//! The committed-change stream operations.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The bound on the events a stream retains.
pub const MAX_RETAINED_STREAM_EVENTS: usize = 4_096;
/// The bound on the events one subscription returns.
pub const MAX_SUBSCRIPTION_EVENTS: usize = 1_024;

// r[impl molten.observations.stream]
/// A new stream for one service.
pub fn new_journal(service_id: &str, stream_epoch: u64) -> Result<SealedChangeJournal, JournalError> {
    if service_id.is_empty() {
        return Err(JournalError::MissingServiceId);
    }
    if stream_epoch == 0 {
        return Err(JournalError::MissingStreamEpoch);
    }
    Ok(SealedChangeJournal {
        service_id: service_id.to_string(),
        stream_epoch,
        revision: 0,
        events: Vec::new(),
        first_retained_revision: 0,
        state_ref: None,
    })
}

/// Commit one service transition.
///
/// The state reference, the events, and the stream position advance together:
/// the caller observes the new state and the new position together, or neither.
/// A transition that commits several events commits them in one revision with
/// increasing ordinals.
pub fn commit_transition(
    journal: &mut SealedChangeJournal,
    input: &CommitInput,
) -> Result<Vec<SealedChangeEvent>, JournalError> {
    // r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
    if !crate::fabric::valid_blake3_ref(&input.payload_ref) {
        return Err(JournalError::InvalidPayloadRef);
    }
    if !crate::fabric::valid_blake3_ref(&input.state_ref) {
        return Err(JournalError::InvalidStateRef);
    }
    if input.event_count == 0 {
        return Err(JournalError::InvalidEventCount);
    }
    let revision = journal.revision.checked_add(1).ok_or(JournalError::RevisionOverflow)?;
    let event_count = usize::try_from(input.event_count).map_err(|_| JournalError::InvalidEventCount)?;
    let mut committed = Vec::with_capacity(event_count);
    for ordinal in 0..input.event_count {
        let event = SealedChangeEvent {
            event_ref: String::new(),
            service_id: journal.service_id.clone(),
            stream_epoch: journal.stream_epoch,
            revision,
            ordinal,
            payload_ref: input.payload_ref.clone(),
            committed_at_tick: input.committed_at_tick,
        };
        let event_ref = sealed_change_digest(&event);
        committed.push(SealedChangeEvent { event_ref, ..event });
    }
    journal.events.extend(committed.iter().cloned());
    journal.revision = revision;
    journal.state_ref = Some(input.state_ref.clone());
    if journal.events.len() > MAX_RETAINED_STREAM_EVENTS {
        let overflow = journal.events.len().saturating_sub(MAX_RETAINED_STREAM_EVENTS);
        journal.events.drain(0..overflow);
        journal.first_retained_revision = journal.events.first().map(|event| event.revision).unwrap_or(revision);
    }
    debug_assert_eq!(committed.len(), event_count);
    debug_assert!(journal.events.len() <= MAX_RETAINED_STREAM_EVENTS);
    Ok(committed)
}

// r[impl molten.observations.cursors]
/// Subscribe from the inclusive next-event cursor.
///
/// The subscription is bounded. A cursor behind the retained window produces an
/// explicit retention gap, a cursor from a prior epoch is rejected, and a cursor
/// for another service is refused.
pub fn subscribe(
    journal: &SealedChangeJournal,
    cursor: &JournalCursor,
    buffer_bound: u32,
) -> Result<SubscriptionOutcome, JournalError> {
    let buffer_bound = usize::try_from(buffer_bound).map_err(|_| JournalError::InvalidBufferBound)?;
    if buffer_bound == 0 || buffer_bound > MAX_SUBSCRIPTION_EVENTS {
        return Err(JournalError::InvalidBufferBound);
    }
    if cursor.service_id != journal.service_id {
        return Ok(SubscriptionOutcome::ForeignService {
            service_id: cursor.service_id.clone(),
        });
    }
    if cursor.stream_epoch != journal.stream_epoch {
        return Ok(SubscriptionOutcome::StaleEpoch {
            current_epoch: journal.stream_epoch,
        });
    }
    if cursor.revision < journal.first_retained_revision
        || journal
            .events
            .first()
            .is_some_and(|first| cursor.revision == first.revision && cursor.ordinal < first.ordinal)
    {
        return Ok(SubscriptionOutcome::RetentionGap {
            resnapshot_from: JournalCursor::start(&journal.service_id, journal.stream_epoch),
        });
    }
    let mut events = Vec::with_capacity(buffer_bound);
    for event in &journal.events {
        let is_after_cursor =
            event.revision > cursor.revision || (event.revision == cursor.revision && event.ordinal >= cursor.ordinal);
        if is_after_cursor {
            if events.len() == buffer_bound {
                break;
            }
            events.push(event.clone());
        }
    }
    let next_cursor = events.last().map(JournalCursor::after).unwrap_or_else(|| cursor.clone());
    debug_assert!(events.len() <= buffer_bound);
    debug_assert_eq!(next_cursor.service_id, journal.service_id);
    Ok(SubscriptionOutcome::Events { events, next_cursor })
}

// r[impl molten.observations.cursors]
/// Take a snapshot and the watermark that starts the stream from it.
///
/// The watermark is the position after the last committed event, so the
/// combined view of the snapshot and the events from the watermark onward
/// cannot miss a committed change.
pub fn snapshot_with_watermark(journal: &SealedChangeJournal) -> SnapshotWithWatermark {
    let watermark = journal
        .events
        .last()
        .map(JournalCursor::after)
        .unwrap_or_else(|| JournalCursor::start(&journal.service_id, journal.stream_epoch));
    SnapshotWithWatermark {
        state_ref: journal.state_ref.clone(),
        watermark,
        revision: journal.revision,
    }
}
