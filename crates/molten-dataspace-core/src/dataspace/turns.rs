//! Step application, turn commit and rollback, and actor scope cleanup.

use super::*;
use crate::denial::*;
use crate::predicates::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type StepOutcome = (Vec<RuntimeEvent>, Option<RuntimePredicateReceipt>);
type TurnReceipt = (Vec<RuntimeEvent>, RuntimePredicateReceipt);

impl RuntimeState {
    /// Apply a step; a denied step rolls back with the denial in the rolled-back event.
    ///
    /// The rollback reason embeds the shell rendering of the denial, which is part of the event's
    /// canonical identity.
    pub fn apply_step(&mut self, step: &RuntimeStep) -> Vec<RuntimeEvent> {
        match self.apply_step_with_predicate_receipt(step) {
            Ok((events, _receipt)) => events,
            Err(error) => self.rollback_turn(
                PendingTurn::new(),
                step.primary_actor().to_string(),
                format!("runtime predicate denied step: {}", error.shell_display()),
            ),
        }
    }

    /// Apply a step whose turn carries the given cause.
    ///
    /// The cause comes from the transition input. It is never derived from a wall clock, and it
    /// becomes part of the committed turn record.
    pub fn apply_step_with_cause(&mut self, step: &RuntimeStep, cause: &RuntimeTurnCause) -> Result<StepOutcome> {
        let turn = match step {
            RuntimeStep::Clock { actor } => return Ok((self.local_clock_events(actor)?, None)),
            RuntimeStep::Random { actor, upper } => return Ok((self.local_random_events(actor, *upper)?, None)),
            RuntimeStep::Send { .. }
            | RuntimeStep::Observe { .. }
            | RuntimeStep::Assert { .. }
            | RuntimeStep::Retract { .. } => self.begin_turn_with_cause(step, cause),
        };
        let (events, receipt) = self.commit_turn_with_predicate_receipt(turn)?;
        Ok((events, Some(receipt)))
    }

    pub fn apply_step_with_predicate_receipt(&mut self, step: &RuntimeStep) -> Result<StepOutcome> {
        self.apply_step_with_cause(step, &RuntimeTurnCause::external("runtime-step"))
    }

    pub fn begin_turn(&self, step: &RuntimeStep) -> PendingTurn {
        self.begin_turn_with_cause(step, &RuntimeTurnCause::external("runtime-step"))
    }

    /// Begin a turn whose cause names why the turn runs.
    pub fn begin_turn_with_cause(&self, step: &RuntimeStep, cause: &RuntimeTurnCause) -> PendingTurn {
        let mut turn = PendingTurn::with_cause(step.primary_actor().to_string(), cause.clone());
        staging::stage_step(self, &mut turn, step);
        turn
    }

    pub(crate) fn commit_turn(&mut self, turn: PendingTurn) -> Vec<RuntimeEvent> {
        let after = committed_turn_snapshot(&self.snapshot(), &turn);
        self.overwrite_from_snapshot(after);
        let mut events = turn.events;
        let event_refs = events.iter().map(RuntimeEvent::event_ref).collect();
        events.push(RuntimeEvent::TurnCommitted {
            actor: turn.actor,
            cause: turn.cause,
            event_refs,
        });
        events
    }

    // r[impl molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    /// Commit a staged turn, or roll it back when staging already decided the turn cannot commit.
    ///
    /// A staged rollback (for example a retraction of an assertion the actor does not hold) leaves
    /// state untouched and returns only the `TurnRolledBack` event with a receipt evaluated for the
    /// rolled-back outcome; it never appends `TurnCommitted` or a committed-outcome receipt.
    pub fn commit_turn_with_predicate_receipt(&mut self, turn: PendingTurn) -> Result<TurnReceipt> {
        if let Some((actor, reason)) = staged_rollback(&turn) {
            return Ok(self.rollback_turn_with_outcome(turn, actor, reason, TurnOutcome::RolledBack));
        }
        let before = self.snapshot();
        let mut preview = self.clone();
        let events = preview.commit_turn(turn.clone());
        let after = preview.snapshot();
        let receipt = evaluate_turn_transition(&before, &turn, &after, TurnOutcome::Committed);
        if receipt.decision != PredicateDecision::Pass {
            return Err(KernelError::Turn("runtime turn predicate denied commit".into()));
        }
        *self = preview;
        Ok((events, receipt))
    }

    pub fn rollback_turn(
        &self,
        _turn: PendingTurn,
        actor: impl Into<String>,
        reason: impl Into<String>,
    ) -> Vec<RuntimeEvent> {
        vec![RuntimeEvent::TurnRolledBack {
            actor: actor.into(),
            reason: reason.into(),
        }]
    }

    pub fn rollback_turn_with_predicate_receipt(
        &self,
        turn: PendingTurn,
        actor: impl Into<String>,
        reason: impl Into<String>,
    ) -> TurnReceipt {
        self.rollback_turn_with_outcome(turn, actor, reason, TurnOutcome::Denied)
    }

    fn rollback_turn_with_outcome(
        &self,
        turn: PendingTurn,
        actor: impl Into<String>,
        reason: impl Into<String>,
        outcome: TurnOutcome,
    ) -> TurnReceipt {
        let before = self.snapshot();
        let receipt = evaluate_turn_transition(&before, &turn, &before, outcome);
        let events = self.rollback_turn(turn, actor, reason);
        (events, receipt)
    }

    pub fn cleanup_actor_scope(&mut self, actor: &str) -> RuntimeScopeCleanup {
        let mut assertion_refs: Vec<String> = self
            .assertions
            .iter()
            .filter(|assertion| assertion.actor == actor)
            .map(|assertion| assertion.assertion_ref())
            .collect();
        let mut observer_refs: Vec<String> = self
            .observers
            .iter()
            .filter(|observer| observer.actor == actor)
            .map(|observer| observer.observer_ref())
            .collect();
        let mut message_refs: Vec<String> = self
            .messages
            .iter()
            .filter(|message| message.from == actor || message.to == actor)
            .map(|message| message.message_ref())
            .collect();
        assertion_refs.sort();
        observer_refs.sort();
        message_refs.sort();
        self.assertions.retain(|assertion| assertion.actor != actor);
        self.observers.retain(|observer| observer.actor != actor);
        self.messages.retain(|message| message.from != actor && message.to != actor);
        self.facets.retain(|_, facet| facet.actor != actor);
        debug_assert!(!self.assertions.iter().any(|assertion| assertion.actor == actor));
        debug_assert!(!self.observers.iter().any(|observer| observer.actor == actor));
        RuntimeScopeCleanup {
            actor: actor.to_owned(),
            assertion_refs,
            observer_refs,
            message_refs,
            cause: RuntimeTurnCause::Cleanup,
        }
    }
}

/// The rollback a turn's staging already decided, if any.
fn staged_rollback(turn: &PendingTurn) -> Option<(String, String)> {
    turn.events.iter().find_map(|event| match event {
        RuntimeEvent::TurnRolledBack { actor, reason } => Some((actor.clone(), reason.clone())),
        RuntimeEvent::MessageDelivered { .. }
        | RuntimeEvent::ObserveRegistered { .. }
        | RuntimeEvent::AssertionObserved { .. }
        | RuntimeEvent::AssertionCommitted { .. }
        | RuntimeEvent::AssertionRetracted { .. }
        | RuntimeEvent::AssertionRetractionObserved { .. }
        | RuntimeEvent::FacetCreated { .. }
        | RuntimeEvent::FacetStopped { .. }
        | RuntimeEvent::FacetStopHandlerRan { .. }
        | RuntimeEvent::EffectRequest { .. }
        | RuntimeEvent::EffectResponse { .. }
        | RuntimeEvent::AdmissionDecision { .. }
        | RuntimeEvent::TurnCommitted { .. } => None,
    })
}
