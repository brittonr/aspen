//! Facet turns: create, scoped assert/observe/retract, and the ordered stop of a facet subtree.

use alloc::collections::BTreeMap;
use alloc::collections::BTreeSet;

use molten_preserves_core::bounded::push;

use super::MAX_FACET_DEPTH;
use super::MAX_FACET_ID_BYTES;
use super::MAX_FACETS;
use super::RuntimeState;
use super::staging::VisibilityChange;
use super::staging::observe_value_matches;
use crate::error::DataspaceError;
use crate::error::Result;
use crate::predicates::RuntimePredicateReceipt;
use crate::turn::PendingTurn;
use crate::turn::RuntimeAssertion;
use crate::turn::RuntimeEvent;
use crate::turn::RuntimeFacet;
use crate::turn::RuntimeFacetState;
use crate::turn::RuntimeTurnCause;
use crate::turn::TurnAction;
use crate::value::RuntimeValue;

type TurnReceipt = (Vec<RuntimeEvent>, RuntimePredicateReceipt);

/// The facets stopping in one turn and, per retracted value, how many visible owners remain after
/// the retractions staged so far.
struct FacetStopScope {
    stopping: BTreeSet<String>,
    remaining_owners: BTreeMap<RuntimeValue, usize>,
}

/// A facet turn attributed to the actor that owns the facet.
fn facet_turn(actor: &str) -> PendingTurn {
    PendingTurn::with_cause(actor.to_string(), RuntimeTurnCause::external("runtime-turn"))
}

fn facet_error(message: String) -> DataspaceError {
    DataspaceError::Facet(message)
}

pub(crate) fn validate_facet_token(label: &str, value: &str) -> Result<()> {
    if value.is_empty() {
        return Err(facet_error(format!("{label} must not be empty")));
    }
    if value.len() > MAX_FACET_ID_BYTES {
        return Err(facet_error(format!("{label} exceeds {MAX_FACET_ID_BYTES} bytes")));
    }
    if !value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b':' | b'.')) {
        return Err(facet_error(format!("{label} must use ASCII alphanumeric, underscore, dash, colon, or dot bytes")));
    }
    Ok(())
}

/// A new facet in the running state.
pub struct FacetCreate<'a> {
    pub actor: &'a str,
    pub facet_id: &'a str,
    pub parent: Option<&'a str>,
    pub stop_handler_ref: Option<&'a str>,
}

impl RuntimeState {
    pub fn apply_facet_create(
        &mut self,
        actor: &str,
        facet_id: &str,
        parent: Option<&str>,
        stop_handler_ref: Option<&str>,
    ) -> Result<TurnReceipt> {
        self.create_facet(FacetCreate {
            actor,
            facet_id,
            parent,
            stop_handler_ref,
        })
    }

    fn create_facet(&mut self, input: FacetCreate<'_>) -> Result<TurnReceipt> {
        self.validate_new_facet(input.actor, input.facet_id, input.parent)?;
        if let Some(handler) = input.stop_handler_ref {
            validate_facet_token("facet stop handler", handler)?;
        }
        let facet = RuntimeFacet {
            facet_id: input.facet_id.to_string(),
            actor: input.actor.to_string(),
            parent: input.parent.map(str::to_string),
            state: RuntimeFacetState::Running,
            stop_handler_ref: input.stop_handler_ref.map(str::to_string),
        };
        let mut turn = facet_turn(input.actor);
        turn.events.push(RuntimeEvent::FacetCreated {
            facet_id: input.facet_id.to_string(),
            actor: input.actor.to_string(),
            parent: input.parent.map(str::to_string),
        });
        turn.actions.push(TurnAction::FacetCreate(facet));
        self.commit_turn_with_predicate_receipt(turn)
    }

    pub fn apply_facet_assert(&mut self, actor: &str, facet_id: &str, value: &RuntimeValue) -> Result<TurnReceipt> {
        self.require_running_facet(actor, facet_id)?;
        let mut turn = facet_turn(actor);
        self.stage_assert(&mut turn, actor, value, Some(facet_id));
        self.commit_turn_with_predicate_receipt(turn)
    }

    pub fn apply_facet_observe(&mut self, actor: &str, facet_id: &str, pattern: &RuntimeValue) -> Result<TurnReceipt> {
        self.require_running_facet(actor, facet_id)?;
        let mut turn = facet_turn(actor);
        self.stage_observe(&mut turn, actor, pattern, Some(facet_id));
        self.commit_turn_with_predicate_receipt(turn)
    }

    pub fn apply_facet_retract(&mut self, actor: &str, facet_id: &str, value: &RuntimeValue) -> Result<TurnReceipt> {
        self.require_running_facet(actor, facet_id)?;
        let mut turn = facet_turn(actor);
        self.stage_retract(&mut turn, actor, value, Some(facet_id));
        self.commit_turn_with_predicate_receipt(turn)
    }

    pub fn apply_facet_stop(&mut self, actor: &str, facet_id: &str) -> Result<TurnReceipt> {
        self.require_running_facet(actor, facet_id)?;
        let mut turn = facet_turn(actor);
        let order = self.facet_stop_order(facet_id)?;
        let mut scope = FacetStopScope {
            stopping: order.iter().cloned().collect(),
            remaining_owners: BTreeMap::new(),
        };
        for id in &order {
            self.stage_single_facet_stop(&mut turn, id, &mut scope);
        }
        self.commit_turn_with_predicate_receipt(turn)
    }

    fn running_children(&self, id: &str) -> Vec<String> {
        let mut children = self
            .facets
            .iter()
            .filter(|(_, facet)| facet.parent.as_deref() == Some(id) && facet.state == RuntimeFacetState::Running)
            .map(|(child, _)| child.to_string())
            .collect::<Vec<_>>();
        children.sort();
        children
    }

    /// The facet and its running descendants, children before parents.
    fn facet_stop_order(&self, facet_id: &str) -> Result<Vec<String>> {
        let mut order = Vec::new();
        let mut stack = vec![(facet_id.to_string(), false)];
        let stack_bound = MAX_FACETS.saturating_mul(2);
        while let Some((id, expanded)) = stack.pop() {
            if expanded {
                push(&mut order, id, MAX_FACETS, "facet stop order")?;
                continue;
            }
            push(&mut stack, (id.clone(), true), stack_bound, "facet stop stack")?;
            for child in self.running_children(&id).into_iter().rev() {
                push(&mut stack, (child, false), stack_bound, "facet stop stack")?;
            }
        }
        Ok(order)
    }

    // r[impl molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    /// Stage one facet's stop: retract its assertions, notify every surviving observer when the
    /// last visible owner of a value disappears, remove its observers, and run its stop handler.
    ///
    /// Observers owned by facets stopping in the same turn are removed with their facet and are
    /// not notified. A value stays visible while any owner outside the stopped facets still
    /// asserts it.
    fn stage_single_facet_stop(&self, turn: &mut PendingTurn, facet_id: &str, scope: &mut FacetStopScope) {
        for assertion in self.assertions.iter().filter(|assertion| assertion.facet.as_deref() == Some(facet_id)) {
            self.stage_facet_retraction(turn, assertion, scope);
        }
        for observer in self.observers.iter().filter(|observer| observer.facet.as_deref() == Some(facet_id)) {
            turn.actions.push(TurnAction::RemoveObserver(observer.clone()));
        }
        turn.events.push(RuntimeEvent::FacetStopped {
            facet_id: facet_id.to_string(),
        });
        turn.actions.push(TurnAction::FacetStop(facet_id.to_string()));
        if let Some(handler) = self.facets.get(facet_id).and_then(|facet| facet.stop_handler_ref.as_ref()) {
            turn.events.push(RuntimeEvent::FacetStopHandlerRan {
                facet_id: facet_id.to_string(),
                handler_ref: handler.clone(),
            });
        }
    }

    fn stage_facet_retraction(&self, turn: &mut PendingTurn, assertion: &RuntimeAssertion, scope: &mut FacetStopScope) {
        turn.events.push(RuntimeEvent::AssertionRetracted {
            actor: assertion.actor.clone(),
            value: assertion.value.clone(),
        });
        let remaining = scope
            .remaining_owners
            .entry(assertion.value.clone())
            .or_insert_with(|| self.visible_owner_count(&assertion.value));
        *remaining = remaining.saturating_sub(1);
        if *remaining == 0 {
            let survivors = self.observers.iter().filter(|observer| {
                !observer.facet.as_ref().is_some_and(|facet| scope.stopping.contains(facet))
                    && observe_value_matches(&observer.pattern, &assertion.value)
            });
            for observer in survivors {
                // r[impl molten.preserves_boundary_codegen.pattern_routing]
                let event = VisibilityChange::Disappeared.event(
                    observer.actor.clone(),
                    assertion.actor.clone(),
                    assertion.value.clone(),
                );
                turn.events.push(event);
            }
        }
        turn.actions.push(TurnAction::Retract(assertion.clone()));
    }

    pub(crate) fn require_running_facet(&self, actor: &str, facet_id: &str) -> Result<()> {
        let facet =
            self.facets.get(facet_id).ok_or_else(|| facet_error(format!("unknown runtime facet {facet_id}")))?;
        if facet.actor != actor {
            return Err(facet_error(format!("runtime facet {facet_id} is not owned by actor {actor}")));
        }
        if facet.state != RuntimeFacetState::Running {
            return Err(facet_error(format!("runtime facet {facet_id} is stopped and cannot accept work")));
        }
        Ok(())
    }

    fn validate_new_facet(&self, actor: &str, facet_id: &str, parent: Option<&str>) -> Result<()> {
        validate_facet_token("facet id", facet_id)?;
        if self.facets.contains_key(facet_id) {
            return Err(facet_error(format!("runtime facet {facet_id} already exists")));
        }
        if self.facets.len() >= MAX_FACETS {
            return Err(facet_error("runtime facet bound exceeded".into()));
        }
        match parent {
            Some(parent_id) => self.validate_parent_facet(actor, parent_id),
            None => Ok(()),
        }
    }

    fn validate_parent_facet(&self, actor: &str, parent_id: &str) -> Result<()> {
        let parent = self
            .facets
            .get(parent_id)
            .ok_or_else(|| facet_error(format!("unknown parent runtime facet {parent_id}")))?;
        if parent.actor != actor {
            return Err(facet_error(format!("parent runtime facet {parent_id} is not owned by actor {actor}")));
        }
        if parent.state != RuntimeFacetState::Running {
            return Err(facet_error(format!("parent runtime facet {parent_id} is stopped")));
        }
        if self.facet_depth(parent_id) >= MAX_FACET_DEPTH {
            return Err(facet_error("runtime facet depth bound exceeded".into()));
        }
        Ok(())
    }

    fn facet_depth(&self, facet_id: &str) -> usize {
        let mut depth = 1;
        let mut cursor = self.facets.get(facet_id).and_then(|facet| facet.parent.clone());
        while let Some(parent) = cursor {
            depth += 1;
            cursor = self.facets.get(&parent).and_then(|facet| facet.parent.clone());
        }
        depth
    }
}
