//! Watch event, selector, and informer snapshot DTOs.

/// Kind of resource watch event.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum WatchEventKind {
    Added,
    Modified,
    Deleted,
    Bookmark,
    Compacted,
}

impl WatchEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            WatchEventKind::Added => "added",
            WatchEventKind::Modified => "modified",
            WatchEventKind::Deleted => "deleted",
            WatchEventKind::Bookmark => "bookmark",
            WatchEventKind::Compacted => "compacted",
        }
    }
}

/// Revision cursor — a deterministic replay boundary, not a wall-clock timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RevisionCursor {
    pub cursor: u64,
}

impl RevisionCursor {
    pub fn new(cursor: u64) -> Self {
        Self { cursor }
    }

    pub fn next(self) -> Self {
        Self {
            cursor: self.cursor.saturating_add(1),
        }
    }

    pub fn distance(self, other: RevisionCursor) -> u64 {
        other.cursor.abs_diff(self.cursor)
    }
}

/// Watch event binding resource ref, generation, cursor, authority, and evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchEvent {
    pub resource_ref: String,
    pub resource_type: String,
    pub scope_ref: String,
    pub generation: u64,
    pub kind: WatchEventKind,
    pub prior_cursor: RevisionCursor,
    pub next_cursor: RevisionCursor,
    pub admission_receipt_refs: Vec<String>,
    pub selector_refs: Vec<String>,
    pub observer_authority_refs: Vec<String>,
    pub event_body_ref: String,
    pub evidence_refs: Vec<String>,
}

/// A watch selector backed by explicit observer authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchSelector {
    pub scope_ref: String,
    pub resource_types: Vec<String>,
    pub label_selectors: Vec<LabelSelector>,
    pub field_selectors: Vec<FieldSelector>,
    pub is_cross_scope: bool,
}

/// Label-based selector for resource filtering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelSelector {
    pub key: String,
    pub operator: SelectorOperator,
    pub values: Vec<String>,
}

/// Field-based selector for resource filtering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSelector {
    pub field: String,
    pub operator: SelectorOperator,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SelectorOperator {
    Equals,
    NotEquals,
    In,
    NotIn,
    Exists,
    DoesNotExist,
}

impl SelectorOperator {
    pub fn as_str(self) -> &'static str {
        match self {
            SelectorOperator::Equals => "equals",
            SelectorOperator::NotEquals => "not-equals",
            SelectorOperator::In => "in",
            SelectorOperator::NotIn => "not-in",
            SelectorOperator::Exists => "exists",
            SelectorOperator::DoesNotExist => "does-not-exist",
        }
    }
}

/// An informer snapshot that proves list/watch cache consistency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InformerSnapshot {
    pub initial_list_ref: String,
    pub starting_cursor: RevisionCursor,
    pub applied_watch_event_refs: Vec<String>,
    pub final_cursor: RevisionCursor,
    pub selector_refs: Vec<String>,
    pub observer_authority_refs: Vec<String>,
    pub cache_state_ref: String,
}

/// Input to informer snapshot validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InformerValidationInput {
    pub initial_list_ref: String,
    pub starting_cursor: RevisionCursor,
    pub watch_events: Vec<WatchEvent>,
    pub final_cursor: RevisionCursor,
    pub snapshot: InformerSnapshot,
}

/// Result of informer validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InformerValidationResult {
    pub pass: bool,
    pub cache_current: bool,
    pub diagnostics: Vec<String>,
}
