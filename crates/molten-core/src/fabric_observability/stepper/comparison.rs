//! Deterministic key-level state diffs and first-divergence comparison for time-travel sessions.

use alloc::collections::*;

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Before/after byte pair for one changed state entry between two cursors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateEntryChange {
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}

/// Deterministic key-level diff between two state snapshots along a time-travel session.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateDiff {
    pub from_cursor: u64,
    pub to_cursor: u64,
    pub from_state_root: String,
    pub to_state_root: String,
    pub added: BTreeMap<String, Vec<u8>>,
    pub removed: BTreeMap<String, Vec<u8>>,
    pub changed: BTreeMap<String, StateEntryChange>,
}

impl StateDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }

    /// Lexicographically first differing key across `added`, `removed`, and `changed`.
    pub fn first_key(&self) -> Option<&str> {
        let added = self.added.keys().next().map(String::as_str);
        let removed = self.removed.keys().next().map(String::as_str);
        let changed = self.changed.keys().next().map(String::as_str);
        [added, removed, changed].into_iter().flatten().min()
    }
}

/// Category of the earliest divergence found between a recorded capsule and a candidate replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeTravelDivergenceKind {
    MissingTurn,
    TurnIndexMismatch,
    CausalIndexMismatch,
    StateRootMismatch,
    StateEntryMismatch,
    EffectMismatch,
    UnexpectedExtraTurn,
}

/// Exact earliest turn and key-level detail where a candidate replay diverged from the capsule.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeTravelDivergence {
    pub turn_index: u64,
    pub kind: TimeTravelDivergenceKind,
    pub expected_state_root: String,
    pub actual_state_root: Option<String>,
    pub first_diverging_key: Option<String>,
    pub state_diff: Option<StateDiff>,
}

pub(super) struct StateSnapshotView<'a> {
    pub(super) cursor: u64,
    pub(super) state_root: &'a str,
    pub(super) entries: &'a BTreeMap<String, Vec<u8>>,
}

pub(super) fn compare_turn_outcome(
    expected: &CapsuleTurnRecord,
    actual: &ReplayTurnOutcome,
) -> Option<TimeTravelDivergence> {
    if actual.turn_index != expected.turn_index {
        return Some(divergence_without_diff(
            expected.turn_index,
            TimeTravelDivergenceKind::TurnIndexMismatch,
            RootPair {
                expected: &expected.after_state_root,
                actual: &actual.after_state_root,
            },
        ));
    }
    if has_causal_index_mismatch(expected, actual) {
        return Some(divergence_without_diff(
            expected.turn_index,
            TimeTravelDivergenceKind::CausalIndexMismatch,
            RootPair {
                expected: &expected.after_state_root,
                actual: &actual.after_state_root,
            },
        ));
    }
    let diff = compute_state_diff(
        StateSnapshotView {
            cursor: expected.turn_index,
            state_root: &expected.after_state_root,
            entries: &expected.state_entries_after,
        },
        StateSnapshotView {
            cursor: actual.turn_index,
            state_root: &actual.after_state_root,
            entries: &actual.state_entries_after,
        },
    );
    if actual.after_state_root != expected.after_state_root {
        let first_key = diff.first_key().map(ToOwned::to_owned);
        return Some(TimeTravelDivergence {
            turn_index: expected.turn_index,
            kind: TimeTravelDivergenceKind::StateRootMismatch,
            expected_state_root: expected.after_state_root.clone(),
            actual_state_root: Some(actual.after_state_root.clone()),
            first_diverging_key: first_key,
            state_diff: Some(diff),
        });
    }
    if !diff.is_empty() {
        let first_key = diff.first_key().map(ToOwned::to_owned);
        return Some(TimeTravelDivergence {
            turn_index: expected.turn_index,
            kind: TimeTravelDivergenceKind::StateEntryMismatch,
            expected_state_root: expected.after_state_root.clone(),
            actual_state_root: Some(actual.after_state_root.clone()),
            first_diverging_key: first_key,
            state_diff: Some(diff),
        });
    }
    if actual.effects != expected.effects {
        return Some(divergence_without_diff(
            expected.turn_index,
            TimeTravelDivergenceKind::EffectMismatch,
            RootPair {
                expected: &expected.after_state_root,
                actual: &actual.after_state_root,
            },
        ));
    }
    None
}

pub(super) fn compute_state_diff(from: StateSnapshotView<'_>, to: StateSnapshotView<'_>) -> StateDiff {
    let added = to
        .entries
        .iter()
        .filter(|(key, _)| !from.entries.contains_key(*key))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let removed = from
        .entries
        .iter()
        .filter(|(key, _)| !to.entries.contains_key(*key))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let changed = from
        .entries
        .iter()
        .filter_map(|(key, before)| {
            let after = to.entries.get(key)?;
            (before != after).then(|| {
                (key.clone(), StateEntryChange {
                    before: before.clone(),
                    after: after.clone(),
                })
            })
        })
        .collect();
    StateDiff {
        from_cursor: from.cursor,
        to_cursor: to.cursor,
        from_state_root: from.state_root.to_string(),
        to_state_root: to.state_root.to_string(),
        added,
        removed,
        changed,
    }
}

fn has_causal_index_mismatch(expected: &CapsuleTurnRecord, actual: &ReplayTurnOutcome) -> bool {
    let is_same_cause =
        actual.cause_kind == expected.cause_kind && actual.causal_parent_ref == expected.causal_parent_ref;
    let is_same_actor = actual.actor_incarnation_id == expected.actor_incarnation_id
        && actual.actor_generation == expected.actor_generation;
    !is_same_cause || !is_same_actor
}

struct RootPair<'a> {
    expected: &'a str,
    actual: &'a str,
}

fn divergence_without_diff(
    turn_index: u64,
    kind: TimeTravelDivergenceKind,
    roots: RootPair<'_>,
) -> TimeTravelDivergence {
    TimeTravelDivergence {
        turn_index,
        kind,
        expected_state_root: roots.expected.to_string(),
        actual_state_root: Some(roots.actual.to_string()),
        first_diverging_key: None,
        state_diff: None,
    }
}
