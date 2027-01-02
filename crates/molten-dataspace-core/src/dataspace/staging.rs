//! Turn staging: the actions and events a step stages before commit.

use alloc::collections::*;

use super::*;
use crate::datum::*;
use crate::predicates::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Whether an observe pattern value matches a candidate; an unreadable pattern matches nothing.
pub(crate) fn observe_value_matches(pattern_value: &RuntimeValue, candidate: &RuntimeValue) -> bool {
    RuntimePattern::from_observe_value(pattern_value)
        .and_then(|pattern| pattern.matches_value(candidate).map(|(is_match, _bindings)| is_match))
        .unwrap_or(false)
}

pub(crate) fn has_visible_assertion(state: &RuntimeState, value: &RuntimeValue) -> bool {
    state.assertions.iter().any(|assertion| assertion.value == *value)
}

pub(crate) fn holds_assertion(state: &RuntimeState, actor: &str, facet: Option<&str>, value: &RuntimeValue) -> bool {
    state
        .assertions
        .iter()
        .any(|assertion| assertion.actor == actor && assertion.facet.as_deref() == facet && assertion.value == *value)
}

pub(crate) fn visible_owner_count(state: &RuntimeState, value: &RuntimeValue) -> usize {
    state.assertions.iter().filter(|assertion| assertion.value == *value).count()
}

pub(crate) fn stage_step(state: &RuntimeState, turn: &mut PendingTurn, step: &RuntimeStep) {
    match step {
        RuntimeStep::Send { from, to, body } => {
            let message = RuntimeMessage {
                from: from.clone(),
                to: to.clone(),
                body: body.clone(),
            };
            turn.events.push(RuntimeEvent::MessageDelivered {
                from: from.clone(),
                to: to.clone(),
                body: body.clone(),
            });
            turn.actions.push(TurnAction::Send(message));
        }
        RuntimeStep::Observe { actor, pattern } => stage_observe(state, turn, actor, pattern, None),
        RuntimeStep::Assert { actor, value } => stage_assert(state, turn, actor, value, None),
        RuntimeStep::Retract { actor, value } => stage_retract(state, turn, actor, value, None),
        RuntimeStep::Clock { .. } | RuntimeStep::Random { .. } => {}
    }
}

pub(crate) fn stage_observe(
    state: &RuntimeState,
    turn: &mut PendingTurn,
    actor: &str,
    pattern: &RuntimeValue,
    facet: Option<&str>,
) {
    let observer = RuntimeObserver {
        actor: actor.to_string(),
        pattern: pattern.clone(),
        facet: facet.map(str::to_string),
    };
    turn.events.push(RuntimeEvent::ObserveRegistered {
        actor: actor.to_string(),
        pattern: pattern.clone(),
    });
    let mut notified = BTreeSet::new();
    let matching = state.assertions.iter().filter(|assertion| observe_value_matches(pattern, &assertion.value));
    for assertion in matching.filter(|assertion| notified.insert(assertion.value.clone())) {
        // r[impl molten.preserves_boundary_codegen.pattern_routing]
        turn.events.push(RuntimeEvent::AssertionObserved {
            observer: observer.actor.clone(),
            owner: assertion.actor.clone(),
            value: assertion.value.clone(),
        });
    }
    turn.actions.push(TurnAction::Observe(observer));
    debug_assert!(notified.len() <= state.assertions.len());
    debug_assert!(!turn.events.is_empty());
}

pub(crate) fn stage_assert(
    state: &RuntimeState,
    turn: &mut PendingTurn,
    actor: &str,
    value: &RuntimeValue,
    facet: Option<&str>,
) {
    let assertion = RuntimeAssertion {
        actor: actor.to_string(),
        value: value.clone(),
        facet: facet.map(str::to_string),
    };
    let is_newly_visible = !has_visible_assertion(state, value);
    turn.events.push(RuntimeEvent::AssertionCommitted {
        actor: actor.to_string(),
        value: value.clone(),
    });
    if is_newly_visible {
        notify_observers(state, turn, actor, value, VisibilityChange::Appeared);
    }
    turn.actions.push(TurnAction::Assert(assertion));
}

pub(crate) fn stage_retract(
    state: &RuntimeState,
    turn: &mut PendingTurn,
    actor: &str,
    value: &RuntimeValue,
    facet: Option<&str>,
) {
    if !holds_assertion(state, actor, facet, value) {
        turn.events.push(RuntimeEvent::TurnRolledBack {
            actor: actor.to_string(),
            reason: RETRACTION_WITHOUT_ASSERTION.to_string(),
        });
        return;
    }
    let assertion = RuntimeAssertion {
        actor: actor.to_string(),
        value: value.clone(),
        facet: facet.map(str::to_string),
    };
    let is_last_owner = visible_owner_count(state, value) == 1;
    turn.events.push(RuntimeEvent::AssertionRetracted {
        actor: actor.to_string(),
        value: value.clone(),
    });
    if is_last_owner {
        notify_observers(state, turn, actor, value, VisibilityChange::Disappeared);
    }
    turn.actions.push(TurnAction::Retract(assertion));
    debug_assert!(holds_assertion(state, actor, facet, value));
    debug_assert!(!turn.events.is_empty());
}

/// Stage one notification event per observer whose pattern matches.
fn notify_observers(
    state: &RuntimeState,
    turn: &mut PendingTurn,
    owner: &str,
    value: &RuntimeValue,
    change: VisibilityChange,
) {
    let owner_name = owner.to_string();
    for observer in state.observers.iter().filter(|observer| observe_value_matches(&observer.pattern, value)) {
        // r[impl molten.preserves_boundary_codegen.pattern_routing]
        turn.events.push(change.event(
            VisibilityActors {
                observer: observer.actor.clone(),
                owner: owner_name.clone(),
            },
            value.clone(),
        ));
    }
}

pub(crate) struct VisibilityActors {
    pub(crate) observer: String,
    pub(crate) owner: String,
}

/// How a staged assertion changed a value's visibility to observers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(crate) enum VisibilityChange {
    Appeared,
    Disappeared,
}

impl VisibilityChange {
    pub(crate) fn event(self, actors: VisibilityActors, value: RuntimeValue) -> RuntimeEvent {
        match self {
            Self::Appeared => RuntimeEvent::AssertionObserved {
                observer: actors.observer,
                owner: actors.owner,
                value,
            },
            Self::Disappeared => RuntimeEvent::AssertionRetractionObserved {
                observer: actors.observer,
                owner: actors.owner,
                value,
            },
        }
    }
}
