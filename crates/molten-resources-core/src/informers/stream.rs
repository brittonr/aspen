//! Watch event ordering, cursor freshness, and selector authority.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Validate an ordered sequence of watch events, returning their event body refs.
pub fn validate_watch_events(events: &[WatchEvent]) -> Result<Vec<String>> {
    if events.is_empty() {
        return Ok(Vec::new());
    }
    ensure_count_at_most("watch event", events.len(), CountLimit(MAX_WATCH_EVENTS))?;
    for (index, event) in events.iter().enumerate() {
        validate_watch_event(index, event)?;
    }
    // Cursors must advance monotonically with no gap between consecutive events.
    for window in events.windows(2) {
        let [previous, current] = window else {
            continue;
        };
        if current.prior_cursor != previous.next_cursor {
            return Err(ResourceError::Denied(Denial::CursorGap {
                previous_next: previous.next_cursor.cursor,
                next: current.next_cursor.cursor,
                prior: current.prior_cursor.cursor,
            }));
        }
    }
    debug_assert!(!events.is_empty());
    debug_assert!(events.len() <= MAX_WATCH_EVENTS);
    Ok(events.iter().map(|event| event.event_body_ref.clone()).collect())
}

fn validate_watch_event(index: usize, event: &WatchEvent) -> Result<()> {
    require_ref(&event.resource_ref, FieldLabel("watch event resource ref"))?;
    validate_non_empty(&event.resource_type, FieldLabel("watch event resource type"))?;
    require_ref(&event.scope_ref, FieldLabel("watch event scope ref"))?;
    if event.generation == 0 {
        return Err(ResourceError::Denied(Denial::WatchEventZeroGeneration { index }));
    }
    require_ref(&event.event_body_ref, FieldLabel("watch event body ref"))?;
    if event.next_cursor.cursor <= event.prior_cursor.cursor {
        return Err(ResourceError::Denied(Denial::NonAdvancingCursor {
            index,
            prior: event.prior_cursor.cursor,
            next: event.next_cursor.cursor,
        }));
    }
    Ok(())
}

/// Validate that a cursor is not stale (too far behind).
pub fn validate_cursor_freshness(resume_cursor: RevisionCursor, retained_window_start: RevisionCursor) -> Result<()> {
    if resume_cursor.cursor < retained_window_start.cursor {
        return Err(ResourceError::Denied(Denial::StaleCursor {
            resume: resume_cursor.cursor,
            window_start: retained_window_start.cursor,
        }));
    }
    Ok(())
}

/// Whether an observer holds authority to issue cross-scope watch selectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CrossScopeAuthority {
    Denied,
    Allowed,
}

/// Validate a watch selector against observer authority.
pub fn validate_selector_authority(
    selector: &WatchSelector,
    cross_scope_authority: CrossScopeAuthority,
    has_label_authority: &[String],
) -> Result<()> {
    if selector.is_cross_scope && cross_scope_authority == CrossScopeAuthority::Denied {
        return Err(ResourceError::Denied(Denial::CrossScopeSelector));
    }
    ensure_count_at_most("label selector", selector.label_selectors.len(), CountLimit(MAX_SELECTOR_LABELS))?;
    ensure_count_at_most("field selector", selector.field_selectors.len(), CountLimit(MAX_SELECTOR_FIELDS))?;
    // Each label selector must be authorized.
    match selector.label_selectors.iter().find(|label| !has_label_authority.contains(&label.key)) {
        Some(label) => Err(ResourceError::Denied(Denial::UnauthorizedLabelSelector { key: label.key.clone() })),
        None => Ok(()),
    }
}
