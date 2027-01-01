//! The finite lifecycle transition relation and action-target matrix, and the checks over them.

use super::vocabulary::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateTransition {
    pub from_state: State,
    pub to_state: State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionTarget {
    pub action: Action,
    pub to_state: State,
}

pub const LIFECYCLE_STATE_COUNT: usize = 10;
pub const LIFECYCLE_ACTION_COUNT: usize = 9;
pub const LIFECYCLE_TRANSITION_COUNT: usize = 15;
pub const LIFECYCLE_ACTION_TARGET_COUNT: usize = 9;

pub const LIFECYCLE_STATES: [State; LIFECYCLE_STATE_COUNT] = [
    State::Declared,
    State::Spawning,
    State::Starting,
    State::Ready,
    State::Degraded,
    State::Stopping,
    State::Stopped,
    State::Failed,
    State::Restarting,
    State::Cleaned,
];

pub const LIFECYCLE_ACTIONS: [Action; LIFECYCLE_ACTION_COUNT] = [
    Action::Spawn,
    Action::Start,
    Action::Ready,
    Action::Degrade,
    Action::Fail,
    Action::Restart,
    Action::Stop,
    Action::Cleanup,
    Action::SupervisorDecision,
];

const fn edge(from_state: State, to_state: State) -> StateTransition {
    StateTransition { from_state, to_state }
}

const fn target(action: Action, to_state: State) -> ActionTarget {
    ActionTarget { action, to_state }
}

pub const LIFECYCLE_TRANSITIONS: [StateTransition; LIFECYCLE_TRANSITION_COUNT] = [
    edge(State::Declared, State::Spawning),
    edge(State::Spawning, State::Starting),
    edge(State::Starting, State::Ready),
    edge(State::Ready, State::Degraded),
    edge(State::Ready, State::Stopping),
    edge(State::Ready, State::Failed),
    edge(State::Degraded, State::Ready),
    edge(State::Degraded, State::Stopping),
    edge(State::Degraded, State::Failed),
    edge(State::Stopping, State::Stopped),
    edge(State::Stopped, State::Cleaned),
    edge(State::Failed, State::Restarting),
    edge(State::Failed, State::Cleaned),
    edge(State::Restarting, State::Starting),
    edge(State::Restarting, State::Cleaned),
];

pub const LIFECYCLE_ACTION_TARGETS: [ActionTarget; LIFECYCLE_ACTION_TARGET_COUNT] = [
    target(Action::Spawn, State::Spawning),
    target(Action::Start, State::Starting),
    target(Action::Ready, State::Ready),
    target(Action::Degrade, State::Degraded),
    target(Action::Fail, State::Failed),
    target(Action::Restart, State::Restarting),
    target(Action::Stop, State::Stopping),
    target(Action::Stop, State::Stopped),
    target(Action::Cleanup, State::Cleaned),
];

pub use self::queries::*;

mod queries {
    use super::*;

    pub fn lifecycle_states() -> &'static [State] {
        &LIFECYCLE_STATES
    }

    pub fn lifecycle_actions() -> &'static [Action] {
        &LIFECYCLE_ACTIONS
    }

    pub fn allowed_transition_relation() -> &'static [StateTransition] {
        &LIFECYCLE_TRANSITIONS
    }

    pub fn action_target_relation() -> &'static [ActionTarget] {
        &LIFECYCLE_ACTION_TARGETS
    }

    pub fn action_matches_target(action: Action, to_state: State) -> bool {
        action == Action::SupervisorDecision
            || LIFECYCLE_ACTION_TARGETS.iter().any(|target| target.action == action && target.to_state == to_state)
    }

    pub fn allowed_transition(from_state: State, to_state: State) -> bool {
        LIFECYCLE_TRANSITIONS
            .iter()
            .any(|transition| transition.from_state == from_state && transition.to_state == to_state)
    }

    pub fn lifecycle_successor_states(from_state: State) -> Vec<State> {
        LIFECYCLE_TRANSITIONS
            .iter()
            .filter(|transition| transition.from_state == from_state)
            .map(|transition| transition.to_state)
            .collect()
    }

    pub fn reachable_lifecycle_states(from_state: State) -> Vec<State> {
        let mut reachable = Vec::with_capacity(LIFECYCLE_STATE_COUNT);
        reachable.push(from_state);
        let mut cursor = 0;
        while let Some(current) = reachable.get(cursor).copied() {
            cursor = cursor.saturating_add(1);
            for successor in lifecycle_successor_states(current) {
                if !reachable.contains(&successor) {
                    reachable.push(successor);
                }
            }
        }
        reachable
    }

    pub fn lifecycle_state_reachable(from_state: State, to_state: State) -> bool {
        reachable_lifecycle_states(from_state).contains(&to_state)
    }
}
