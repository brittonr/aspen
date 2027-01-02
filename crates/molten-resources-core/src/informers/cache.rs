//! Informer snapshot consistency: a snapshot must replay exactly the declared watch events.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Validate informer snapshot consistency.
pub fn validate_informer_snapshot(input: &InformerValidationInput) -> InformerValidationResult {
    match first_inconsistency(input) {
        Some(diagnostic) => InformerValidationResult {
            pass: false,
            cache_current: false,
            diagnostics: vec![diagnostic],
        },
        None => InformerValidationResult {
            pass: true,
            cache_current: true,
            diagnostics: Vec::new(),
        },
    }
}

/// The first way the snapshot disagrees with the declared events and cursors, if any.
fn first_inconsistency(input: &InformerValidationInput) -> Option<String> {
    // Applied events must match declared events.
    if input.snapshot.applied_watch_event_refs.len() != input.watch_events.len() {
        return Some(format!(
            "event count mismatch: snapshot declares {} events but {} were provided",
            input.snapshot.applied_watch_event_refs.len(),
            input.watch_events.len(),
        ));
    }
    if input.snapshot.starting_cursor != input.starting_cursor {
        return Some(format!(
            "starting cursor mismatch: snapshot {:?} vs input {:?}",
            input.snapshot.starting_cursor, input.starting_cursor,
        ));
    }
    // The cursor must advance through every event.
    let mut expected_cursor = input.starting_cursor;
    for (index, event) in input.watch_events.iter().enumerate() {
        if event.prior_cursor != expected_cursor {
            return Some(format!(
                "event {} cursor mismatch: expected {:?} but got {:?}",
                index, expected_cursor, event.prior_cursor,
            ));
        }
        expected_cursor = event.next_cursor;
    }
    if expected_cursor != input.final_cursor {
        return Some(format!(
            "final cursor mismatch: expected {:?} after all events but got {:?}",
            expected_cursor, input.final_cursor,
        ));
    }
    if input.snapshot.final_cursor != input.final_cursor {
        return Some(format!(
            "snapshot final cursor {:?} does not match expected {:?}",
            input.snapshot.final_cursor, input.final_cursor,
        ));
    }
    debug_assert_eq!(expected_cursor, input.final_cursor);
    debug_assert_eq!(input.snapshot.applied_watch_event_refs.len(), input.watch_events.len());
    None
}
