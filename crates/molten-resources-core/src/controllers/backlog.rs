//! The reconcile work queue: event coalescing and bounded retry scheduling.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Coalesce multiple events for the same resource generation into one queue item.
pub fn coalesce_work_queue_item(resource_ref: &str, generation: u64, events: &[String]) -> Result<WorkQueueDecision> {
    require_ref(resource_ref, FieldLabel("resource ref"))?;
    if events.is_empty() {
        return Ok(refused("no events to coalesce".to_string()));
    }
    ensure_count_at_most("coalesce event", events.len(), CountLimit(MAX_COALESCE_EVENTS))?;
    debug_assert!(!events.is_empty());
    debug_assert!(events.len() <= MAX_COALESCE_EVENTS);
    Ok(WorkQueueDecision {
        pass: true,
        item: Some(WorkQueueItem {
            resource_ref: resource_ref.to_string(),
            generation,
            causes: events.iter().map(|event| format!("watch:{event}")).collect(),
            coalesced_event_refs: events.to_vec(),
            retry_attempt: 0,
            backoff_profile: None,
            terminal: false,
            terminal_reason: None,
        }),
        diagnostics: Vec::new(),
    })
}

/// Schedule a retry for a work queue item with bounded backoff.
pub fn schedule_retry(item: &WorkQueueItem, backoff_profile: &str, attempt: u64) -> Result<WorkQueueDecision> {
    if item.terminal {
        return Ok(refused(format!(
            "cannot retry terminal item: {}",
            item.terminal_reason.as_deref().unwrap_or("unknown"),
        )));
    }
    validate_non_empty(backoff_profile, FieldLabel("backoff profile"))?;
    if attempt > MAX_BACKOFF_ATTEMPTS {
        return Ok(refused(format!("retry attempt {attempt} exceeds maximum {MAX_BACKOFF_ATTEMPTS}")));
    }
    debug_assert!(!item.terminal);
    debug_assert!(attempt <= MAX_BACKOFF_ATTEMPTS);
    Ok(WorkQueueDecision {
        pass: true,
        item: Some(WorkQueueItem {
            resource_ref: item.resource_ref.clone(),
            generation: item.generation,
            causes: item.causes.clone(),
            coalesced_event_refs: item.coalesced_event_refs.clone(),
            retry_attempt: attempt,
            backoff_profile: Some(backoff_profile.to_string()),
            terminal: false,
            terminal_reason: None,
        }),
        diagnostics: Vec::new(),
    })
}

fn refused(diagnostic: String) -> WorkQueueDecision {
    WorkQueueDecision {
        pass: false,
        item: None,
        diagnostics: vec![diagnostic],
    }
}
