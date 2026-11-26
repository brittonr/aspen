//! Watch event ordering, cursor freshness, and selector authority.

use super::MAX_SELECTOR_FIELDS;
use super::MAX_SELECTOR_LABELS;
use super::MAX_WATCH_EVENTS;
use super::model::RevisionCursor;
use super::model::WatchEvent;
use super::model::WatchSelector;
use crate::checks::ensure_count_at_most;
use crate::checks::require_ref;
use crate::checks::validate_non_empty;
use crate::error::ResourceError;
use crate::error::Result;

/// Validate an ordered sequence of watch events, returning their event body refs.
pub fn validate_watch_events(events: &[WatchEvent]) -> Result<Vec<String>> {
    if events.is_empty() {
        return Ok(Vec::new());
    }
    ensure_count_at_most("watch event", events.len(), MAX_WATCH_EVENTS)?;
    for (index, event) in events.iter().enumerate() {
        validate_watch_event(index, event)?;
    }
    // Cursors must advance monotonically with no gap between consecutive events.
    for window in events.windows(2) {
        let [previous, current] = window else {
            continue;
        };
        if current.prior_cursor != previous.next_cursor {
            return Err(ResourceError::CursorGap {
                previous_next: previous.next_cursor.cursor,
                next: current.next_cursor.cursor,
                prior: current.prior_cursor.cursor,
            });
        }
    }
    Ok(events.iter().map(|event| event.event_body_ref.clone()).collect())
}

fn validate_watch_event(index: usize, event: &WatchEvent) -> Result<()> {
    require_ref(&event.resource_ref, "watch event resource ref")?;
    validate_non_empty(&event.resource_type, "watch event resource type")?;
    require_ref(&event.scope_ref, "watch event scope ref")?;
    if event.generation == 0 {
        return Err(ResourceError::WatchEventZeroGeneration { index });
    }
    require_ref(&event.event_body_ref, "watch event body ref")?;
    if event.next_cursor.cursor <= event.prior_cursor.cursor {
        return Err(ResourceError::NonAdvancingCursor {
            index,
            prior: event.prior_cursor.cursor,
            next: event.next_cursor.cursor,
        });
    }
    Ok(())
}

/// Validate that a cursor is not stale (too far behind).
pub fn validate_cursor_freshness(resume_cursor: RevisionCursor, retained_window_start: RevisionCursor) -> Result<()> {
    if resume_cursor.cursor < retained_window_start.cursor {
        return Err(ResourceError::StaleCursor {
            resume: resume_cursor.cursor,
            window_start: retained_window_start.cursor,
        });
    }
    Ok(())
}

/// Validate a watch selector against observer authority.
pub fn validate_selector_authority(
    selector: &WatchSelector,
    has_cross_scope_authority: bool,
    has_label_authority: &[String],
) -> Result<()> {
    if selector.is_cross_scope && !has_cross_scope_authority {
        return Err(ResourceError::CrossScopeSelector);
    }
    ensure_count_at_most("label selector", selector.label_selectors.len(), MAX_SELECTOR_LABELS)?;
    ensure_count_at_most("field selector", selector.field_selectors.len(), MAX_SELECTOR_FIELDS)?;
    // Each label selector must be authorized.
    match selector.label_selectors.iter().find(|label| !has_label_authority.contains(&label.key)) {
        Some(label) => Err(ResourceError::UnauthorizedLabelSelector { key: label.key.clone() }),
        None => Ok(()),
    }
}
