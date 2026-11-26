//! Turn staging: the actions and events a step stages before commit.

use alloc::collections::BTreeSet;

use super::RETRACTION_WITHOUT_ASSERTION;
use super::RuntimeState;
use crate::predicates::RuntimePattern;
use crate::turn::PendingTurn;
use crate::turn::RuntimeAssertion;
use crate::turn::RuntimeEvent;
use crate::turn::RuntimeMessage;
use crate::turn::RuntimeObserver;
use crate::turn::RuntimeStep;
use crate::turn::TurnAction;
use crate::value::RuntimeValue;

/// Whether an observe pattern value matches a candidate; an unreadable pattern matches nothing.
pub(crate) fn observe_value_matches(pattern_value: &RuntimeValue, candidate: &RuntimeValue) -> bool {
    RuntimePattern::from_observe_value(pattern_value)
        .and_then(|pattern| pattern.matches_value(candidate).map(|(is_match, _bindings)| is_match))
        .unwrap_or(false)
}

impl RuntimeState {
    pub(crate) fn has_visible_assertion(&self, value: &RuntimeValue) -> bool {
        self.assertions.iter().any(|assertion| assertion.value == *value)
    }

    pub(crate) fn holds_assertion(&self, actor: &str, facet: Option<&str>, value: &RuntimeValue) -> bool {
        self.assertions.iter().any(|assertion| {
            assertion.actor == actor && assertion.facet.as_deref() == facet && assertion.value == *value
        })
    }

    pub(crate) fn visible_owner_count(&self, value: &RuntimeValue) -> usize {
        self.assertions.iter().filter(|assertion| assertion.value == *value).count()
    }

    pub(crate) fn stage_step(&self, turn: &mut PendingTurn, step: &RuntimeStep) {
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
            RuntimeStep::Observe { actor, pattern } => self.stage_observe(turn, actor, pattern, None),
            RuntimeStep::Assert { actor, value } => self.stage_assert(turn, actor, value, None),
            RuntimeStep::Retract { actor, value } => self.stage_retract(turn, actor, value, None),
            RuntimeStep::Clock { .. } | RuntimeStep::Random { .. } => {}
        }
    }

    pub(crate) fn stage_observe(
        &self,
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
        let matching = self.assertions.iter().filter(|assertion| observe_value_matches(pattern, &assertion.value));
        for assertion in matching.filter(|assertion| notified.insert(assertion.value.clone())) {
            // r[impl molten.preserves_boundary_codegen.pattern_routing]
            turn.events.push(RuntimeEvent::AssertionObserved {
                observer: actor.to_string(),
                owner: assertion.actor.clone(),
                value: assertion.value.clone(),
            });
        }
        turn.actions.push(TurnAction::Observe(observer));
    }

    pub(crate) fn stage_assert(&self, turn: &mut PendingTurn, actor: &str, value: &RuntimeValue, facet: Option<&str>) {
        let assertion = RuntimeAssertion {
            actor: actor.to_string(),
            value: value.clone(),
            facet: facet.map(str::to_string),
        };
        let is_newly_visible = !self.has_visible_assertion(value);
        turn.events.push(RuntimeEvent::AssertionCommitted {
            actor: actor.to_string(),
            value: value.clone(),
        });
        if is_newly_visible {
            self.notify_observers(turn, actor, value, VisibilityChange::Appeared);
        }
        turn.actions.push(TurnAction::Assert(assertion));
    }

    pub(crate) fn stage_retract(&self, turn: &mut PendingTurn, actor: &str, value: &RuntimeValue, facet: Option<&str>) {
        if !self.holds_assertion(actor, facet, value) {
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
        let is_last_owner = self.visible_owner_count(value) == 1;
        turn.events.push(RuntimeEvent::AssertionRetracted {
            actor: actor.to_string(),
            value: value.clone(),
        });
        if is_last_owner {
            self.notify_observers(turn, actor, value, VisibilityChange::Disappeared);
        }
        turn.actions.push(TurnAction::Retract(assertion));
    }

    /// Stage one notification event per observer whose pattern matches.
    fn notify_observers(&self, turn: &mut PendingTurn, owner: &str, value: &RuntimeValue, change: VisibilityChange) {
        for observer in self.observers.iter().filter(|observer| observe_value_matches(&observer.pattern, value)) {
            // r[impl molten.preserves_boundary_codegen.pattern_routing]
            turn.events.push(change.event(observer.actor.clone(), owner.to_string(), value.clone()));
        }
    }
}

/// How a staged assertion changed a value's visibility to observers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VisibilityChange {
    Appeared,
    Disappeared,
}

impl VisibilityChange {
    pub(crate) fn event(self, observer: String, owner: String, value: RuntimeValue) -> RuntimeEvent {
        match self {
            Self::Appeared => RuntimeEvent::AssertionObserved { observer, owner, value },
            Self::Disappeared => RuntimeEvent::AssertionRetractionObserved { observer, owner, value },
        }
    }
}
