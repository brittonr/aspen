//! The stable identities of the committed-change stream.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const EVENT_IDENTITY_CONTEXT: &str = "onixresearch.molten.committed-stream.event.identity.v1";
const CURSOR_IDENTITY_CONTEXT: &str = "onixresearch.molten.committed-stream.cursor.identity.v1";

/// The identity of a committed change event.
///
/// The identity binds the service, the epoch, the revision, the ordinal, and
/// the payload reference, so a replayed event keeps one identity.
pub fn sealed_change_digest(event: &SealedChangeEvent) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(EVENT_IDENTITY_CONTEXT);
    for field in [
        event.service_id.as_str(),
        &event.stream_epoch.to_string(),
        &event.revision.to_string(),
        &event.ordinal.to_string(),
        event.payload_ref.as_str(),
    ] {
        update_length(&mut hasher, field.len());
        hasher.update(field.as_bytes());
    }
    format!("blake3:{}", hasher.finalize().to_hex())
}

/// The identity of a stream cursor.
pub fn journal_cursor_digest(cursor: &JournalCursor) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(CURSOR_IDENTITY_CONTEXT);
    for field in [
        cursor.service_id.as_str(),
        &cursor.stream_epoch.to_string(),
        &cursor.revision.to_string(),
        &cursor.ordinal.to_string(),
    ] {
        update_length(&mut hasher, field.len());
        hasher.update(field.as_bytes());
    }
    format!("blake3:{}", hasher.finalize().to_hex())
}

// r[impl molten.observations.authorization]
/// Remove the repeated event identities from a replayed sequence.
///
/// The first occurrence of an identity wins, so the result keeps the commit
/// order. Deduplication never authorizes: an event that was already seen is
/// still an event that a reader must admit.
pub fn deduplicate_events(events: &[SealedChangeEvent]) -> DeduplicationOutcome {
    let mut seen = alloc::collections::BTreeSet::<&str>::new();
    let mut unique = Vec::with_capacity(events.len());
    let duplicate_refs = events
        .iter()
        .filter_map(|event| {
            if seen.insert(event.event_ref.as_str()) {
                unique.push(event.clone());
                None
            } else {
                Some(event.event_ref.clone())
            }
        })
        .collect();
    DeduplicationOutcome {
        events: unique,
        duplicate_refs,
    }
}

fn update_length(hasher: &mut blake3::Hasher, length_bytes: usize) {
    const { assert!(size_of::<usize>() <= size_of::<u64>()) };
    let native = length_bytes.to_be_bytes();
    let mut encoded = [0_u8; size_of::<u64>()];
    let offset_bytes = encoded.len().saturating_sub(native.len());
    encoded[offset_bytes..].copy_from_slice(&native);
    hasher.update(&encoded);
}
