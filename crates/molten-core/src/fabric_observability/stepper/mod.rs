//! Pure deterministic time-travel debugger session over `ReplayComplete` capsules.

use alloc::collections::*;

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod comparison;

pub use comparison::*;

/// Start and end cursor positions for computing a key-level state diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorRange {
    pub from_cursor: u64,
    pub to_cursor: u64,
}

/// Navigation error returned by [`TimeTravelSession`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeTravelIssue {
    AtStartOfTrace,
    AtEndOfTrace,
    CursorOutOfBounds { requested: u64, maximum: u64 },
}

/// Observed outcome of re-executing one turn under a candidate handler or patched component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayTurnOutcome {
    pub turn_index: u64,
    pub actor_incarnation_id: Option<String>,
    pub actor_generation: Option<u64>,
    pub cause_kind: String,
    pub causal_parent_ref: Option<String>,
    pub after_state_root: String,
    pub state_entries_after: BTreeMap<String, Vec<u8>>,
    pub effects: Vec<CapsuleEffectRecord>,
}

impl ReplayTurnOutcome {
    /// Build a matching candidate outcome directly from a recorded [`CapsuleTurnRecord`].
    pub fn from_recorded_turn(turn: &CapsuleTurnRecord) -> Self {
        Self {
            turn_index: turn.turn_index,
            actor_incarnation_id: turn.actor_incarnation_id.clone(),
            actor_generation: turn.actor_generation,
            cause_kind: turn.cause_kind.clone(),
            causal_parent_ref: turn.causal_parent_ref.clone(),
            after_state_root: turn.after_state_root.clone(),
            state_entries_after: turn.state_entries_after.clone(),
            effects: turn.effects.clone(),
        }
    }
}

/// Pure, offline, network-disabled deterministic time-travel debugger session.
///
/// Cursor `0` points at the initial snapshot before turn `0`. Cursor `k` (`1 <= k <= turn_count`)
/// points at the committed state immediately after turn `k - 1`.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeTravelSession {
    capsule: FlightCapsule,
    turn_count: u64,
    cursor: u64,
    is_network_disabled: bool,
}

impl TimeTravelSession {
    /// Open an offline exact-replay session, denying redacted or evicted capsules fail-closed.
    pub fn open_exact_replay(capsule: FlightCapsule) -> Result<Self, Vec<CapsuleIssue>> {
        validate_capsule_for_exact_replay(&capsule)?;
        let turn_count =
            u64::try_from(capsule.turns.len()).map_err(|_| vec![CapsuleIssue::CollectionLimitExceeded("turns")])?;
        Ok(Self {
            capsule,
            turn_count,
            cursor: 0,
            is_network_disabled: true,
        })
    }

    pub const fn cursor(&self) -> u64 {
        self.cursor
    }

    pub const fn turn_count(&self) -> u64 {
        self.turn_count
    }

    pub const fn is_network_disabled(&self) -> bool {
        self.is_network_disabled
    }

    pub const fn capsule(&self) -> &FlightCapsule {
        &self.capsule
    }

    /// State root at the current cursor.
    pub fn current_state_root(&self) -> &str {
        match self.state_root_at(self.cursor) {
            Some(root) => root,
            None => self.capsule.closure.starting_state_root.as_str(),
        }
    }

    /// State entries at the current cursor.
    pub fn current_state_entries(&self) -> &BTreeMap<String, Vec<u8>> {
        match self.state_entries_at(self.cursor) {
            Some(entries) => entries,
            None => &self.capsule.closure.starting_state_entries,
        }
    }

    /// Turn that produced the current cursor (`None` at cursor `0`).
    pub fn current_turn(&self) -> Option<&CapsuleTurnRecord> {
        let index = self.cursor.checked_sub(1).and_then(|pos| usize::try_from(pos).ok())?;
        self.capsule.turns.get(index)
    }

    /// Advance one turn forward and return the executed turn record.
    pub fn step_forward(&mut self) -> Result<&CapsuleTurnRecord, TimeTravelIssue> {
        if self.cursor >= self.turn_count {
            return Err(TimeTravelIssue::AtEndOfTrace);
        }
        let next_index = usize::try_from(self.cursor).map_err(|_| TimeTravelIssue::AtEndOfTrace)?;
        let turn = self.capsule.turns.get(next_index).ok_or(TimeTravelIssue::AtEndOfTrace)?;
        self.cursor = self.cursor.saturating_add(1);
        Ok(turn)
    }

    /// Step one turn backward, returning the new cursor position.
    pub fn step_backward(&mut self) -> Result<u64, TimeTravelIssue> {
        let previous = self.cursor.checked_sub(1).ok_or(TimeTravelIssue::AtStartOfTrace)?;
        self.cursor = previous;
        Ok(self.cursor)
    }

    /// Jump directly to any cursor in `0..=turn_count()`.
    pub fn jump_to_turn(&mut self, target_cursor: u64) -> Result<u64, TimeTravelIssue> {
        if target_cursor > self.turn_count {
            return Err(TimeTravelIssue::CursorOutOfBounds {
                requested: target_cursor,
                maximum: self.turn_count,
            });
        }
        self.cursor = target_cursor;
        Ok(self.cursor)
    }

    /// Compute the deterministic key-level state diff between two cursor positions.
    pub fn diff_between(&self, range: CursorRange) -> Result<StateDiff, TimeTravelIssue> {
        let maximum = self.turn_count;
        let from_root = self.state_root_at(range.from_cursor).ok_or(TimeTravelIssue::CursorOutOfBounds {
            requested: range.from_cursor,
            maximum,
        })?;
        let to_root = self.state_root_at(range.to_cursor).ok_or(TimeTravelIssue::CursorOutOfBounds {
            requested: range.to_cursor,
            maximum,
        })?;
        let from_entries = self.state_entries_at(range.from_cursor).ok_or(TimeTravelIssue::CursorOutOfBounds {
            requested: range.from_cursor,
            maximum,
        })?;
        let to_entries = self.state_entries_at(range.to_cursor).ok_or(TimeTravelIssue::CursorOutOfBounds {
            requested: range.to_cursor,
            maximum,
        })?;
        debug_assert!(range.from_cursor <= maximum);
        debug_assert!(range.to_cursor <= maximum);
        Ok(compute_state_diff(
            StateSnapshotView {
                cursor: range.from_cursor,
                state_root: from_root,
                entries: from_entries,
            },
            StateSnapshotView {
                cursor: range.to_cursor,
                state_root: to_root,
                entries: to_entries,
            },
        ))
    }

    /// Compute the state diff produced by the turn at the current cursor.
    pub fn diff_current_turn(&self) -> Result<StateDiff, TimeTravelIssue> {
        let previous = self.cursor.checked_sub(1).ok_or(TimeTravelIssue::AtStartOfTrace)?;
        self.diff_between(CursorRange {
            from_cursor: previous,
            to_cursor: self.cursor,
        })
    }

    /// Pinpoint the exact first turn and key where `candidate_turns` diverges from this capsule.
    pub fn first_divergence(&self, candidate_turns: &[ReplayTurnOutcome]) -> Option<TimeTravelDivergence> {
        for (index, expected) in self.capsule.turns.iter().enumerate() {
            let Some(actual) = candidate_turns.get(index) else {
                return Some(TimeTravelDivergence {
                    turn_index: expected.turn_index,
                    kind: TimeTravelDivergenceKind::MissingTurn,
                    expected_state_root: expected.after_state_root.clone(),
                    actual_state_root: None,
                    first_diverging_key: None,
                    state_diff: None,
                });
            };
            if let Some(divergence) = compare_turn_outcome(expected, actual) {
                return Some(divergence);
            }
        }
        let extra = candidate_turns.get(self.capsule.turns.len())?;
        debug_assert!(candidate_turns.len() > self.capsule.turns.len());
        debug_assert!(!self.last_state_root().is_empty());
        Some(TimeTravelDivergence {
            turn_index: extra.turn_index,
            kind: TimeTravelDivergenceKind::UnexpectedExtraTurn,
            expected_state_root: self.last_state_root().to_string(),
            actual_state_root: Some(extra.after_state_root.clone()),
            first_diverging_key: None,
            state_diff: None,
        })
    }

    fn state_root_at(&self, cursor: u64) -> Option<&str> {
        if cursor == 0 {
            return Some(self.capsule.closure.starting_state_root.as_str());
        }
        let index = cursor.checked_sub(1).and_then(|pos| usize::try_from(pos).ok())?;
        self.capsule.turns.get(index).map(|turn| turn.after_state_root.as_str())
    }

    fn state_entries_at(&self, cursor: u64) -> Option<&BTreeMap<String, Vec<u8>>> {
        if cursor == 0 {
            return Some(&self.capsule.closure.starting_state_entries);
        }
        let index = cursor.checked_sub(1).and_then(|pos| usize::try_from(pos).ok())?;
        self.capsule.turns.get(index).map(|turn| &turn.state_entries_after)
    }

    fn last_state_root(&self) -> &str {
        self.capsule
            .turns
            .last()
            .map_or(self.capsule.closure.starting_state_root.as_str(), |turn| turn.after_state_root.as_str())
    }
}
