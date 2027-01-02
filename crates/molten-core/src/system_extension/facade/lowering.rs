/// The admitted event presented to a facade turn.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeEvent {
    pub kind: String,
    pub payload_ref: Option<String>,
    pub logical_tick: u64,
    pub expected_turn_sequence: u64,
}

/// An event the facade deferred to a later phase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadePostponedEvent {
    pub kind: String,
    pub payload_ref: Option<String>,
    pub logical_tick: u64,
}

/// The committed facade state handed to a turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeRuntimeState {
    pub generation: super::super::Generation,
    pub incarnation: super::super::Incarnation,
    pub phase: String,
    pub state_ref: Option<String>,
    pub turn_sequence: u64,
    pub postponed: Vec<FacadePostponedEvent>,
    pub completed: bool,
}

/// An effect intent before it binds the executing generation and incarnation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeEffectIntent {
    pub port_id: String,
    pub port_version: String,
    pub operation: String,
    pub input_schema_ref: String,
    pub output_schema_ref: String,
    pub request_ref: String,
    pub accounted_bytes: u64,
}

/// A timer intent before it binds the phase and incarnation that scheduled it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeTimerRequest {
    pub timer_ref: String,
    pub phase: String,
    pub incarnation: super::super::Incarnation,
    pub logical_tick: u64,
    pub ticks: u64,
}

/// A timer intent fenced by the phase and incarnation that scheduled it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeTimerIntent {
    pub timer_ref: String,
    pub phase: String,
    pub incarnation: super::super::Incarnation,
    pub logical_tick: u64,
    pub deadline_tick: u64,
}

/// The application's model result for one admitted turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeModelTurn {
    pub next_phase: String,
    pub next_state_ref: Option<String>,
    pub replies: Vec<String>,
    pub effect_intents: Vec<FacadeEffectIntent>,
    pub timer_requests: Vec<FacadeTimerRequest>,
    pub completed: bool,
}

/// The facade's lowered turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeTurn {
    pub next_phase: String,
    pub next_state_ref: Option<String>,
    pub replies: Vec<String>,
    pub effects: Vec<super::super::TypedEffectRequest>,
    pub timer_intents: Vec<FacadeTimerIntent>,
    pub completed: bool,
    pub turn_sequence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FacadeTurnIssue {
    StaleTurn {
        actual: u64,
        expected: u64,
    },
    IllegalEventForPhase {
        phase: String,
        event: String,
    },
    UnknownEvent {
        event: String,
    },
    UndeclaredPhase {
        phase: String,
    },
    UnknownCompletionPhase {
        phase: String,
    },
    StaleTimer {
        timer_ref: String,
        phase: String,
        incarnation: super::super::Incarnation,
    },
    UnfencedTimer {
        timer_ref: String,
    },
    PostponementOverflow {
        phase: String,
        bound: u64,
    },
    TaskAlreadyCompleted,
    EffectNotBound {
        port_id: String,
        port_version: String,
    },
}

/// Lower the application's model result into the facade's fenced turn.
///
/// The facade owns the fencing: timers bind the phase and incarnation that
/// scheduled them, effects bind the executing generation and incarnation and
/// must name a bound port, and the next phase must be declared by the facade
/// manifest.
pub fn lower_facade_turn(
    extension: &super::super::AdmittedSystemExtensionManifest,
    facade: &super::AdmittedFacadeManifest,
    state: &FacadeRuntimeState,
    model_turn: &FacadeModelTurn,
) -> Result<FacadeTurn, Vec<FacadeTurnIssue>> {
    let timer_intents = lower_timer_requests(facade, state, &model_turn.timer_requests)?;
    let next_phase = if model_turn.completed {
        super::TASK_COMPLETED_PHASE.to_string()
    } else {
        model_turn.next_phase.clone()
    };
    if facade.profile == super::FacadeProfile::StateMachine
        && facade.phase_entry(&next_phase).is_none()
        && next_phase != super::TASK_COMPLETED_PHASE
    {
        return Err(vec![FacadeTurnIssue::UndeclaredPhase { phase: next_phase }]);
    }
    let effects = lower_effect_intents(extension, state, &model_turn.effect_intents)?;
    debug_assert_eq!(timer_intents.len(), model_turn.timer_requests.len());
    debug_assert_eq!(effects.len(), model_turn.effect_intents.len());
    Ok(FacadeTurn {
        next_phase,
        next_state_ref: model_turn.next_state_ref.clone(),
        replies: model_turn.replies.clone(),
        effects,
        timer_intents,
        completed: model_turn.completed,
        turn_sequence: state.turn_sequence.saturating_add(1),
    })
}

/// Fences every requested timer to the phase and incarnation that scheduled it.
fn lower_timer_requests(
    facade: &super::AdmittedFacadeManifest,
    state: &FacadeRuntimeState,
    requests: &[FacadeTimerRequest],
) -> Result<Vec<FacadeTimerIntent>, Vec<FacadeTurnIssue>> {
    let mut issues = Vec::with_capacity(requests.len());
    let mut timer_intents = Vec::with_capacity(requests.len());
    for request in requests {
        if facade.phase_entry(&request.phase).is_none() {
            issues.push(FacadeTurnIssue::UndeclaredPhase {
                phase: request.phase.clone(),
            });
            continue;
        }
        if request.phase != state.phase || request.incarnation != state.incarnation {
            issues.push(FacadeTurnIssue::StaleTimer {
                timer_ref: request.timer_ref.clone(),
                phase: request.phase.clone(),
                incarnation: state.incarnation,
            });
            continue;
        }
        let Some(deadline_tick) = request.logical_tick.checked_add(request.ticks) else {
            issues.push(FacadeTurnIssue::UnfencedTimer {
                timer_ref: request.timer_ref.clone(),
            });
            continue;
        };
        timer_intents.push(FacadeTimerIntent {
            timer_ref: request.timer_ref.clone(),
            phase: request.phase.clone(),
            incarnation: state.incarnation,
            logical_tick: request.logical_tick,
            deadline_tick,
        });
    }
    if issues.is_empty() {
        debug_assert_eq!(timer_intents.len(), requests.len());
        debug_assert!(timer_intents.iter().all(|intent| intent.incarnation == state.incarnation));
        Ok(timer_intents)
    } else {
        Err(issues)
    }
}

/// Binds every effect intent to a declared port and the executing generation and incarnation.
fn lower_effect_intents(
    extension: &super::super::AdmittedSystemExtensionManifest,
    state: &FacadeRuntimeState,
    intents: &[FacadeEffectIntent],
) -> Result<Vec<super::super::TypedEffectRequest>, Vec<FacadeTurnIssue>> {
    let mut issues = Vec::with_capacity(intents.len());
    for intent in intents {
        let is_bound = extension
            .all_port_requirements()
            .any(|requirement| requirement.port_id == intent.port_id && requirement.version == intent.port_version);
        if !is_bound {
            issues.push(FacadeTurnIssue::EffectNotBound {
                port_id: intent.port_id.clone(),
                port_version: intent.port_version.clone(),
            });
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let effects: Vec<_> = intents
        .iter()
        .map(|intent| super::super::TypedEffectRequest {
            target: super::super::EffectTarget::FabricPort(crate::fabric::FabricPortKey {
                port_id: intent.port_id.clone(),
                version: intent.port_version.clone(),
            }),
            operation: intent.operation.clone(),
            input_schema_ref: intent.input_schema_ref.clone(),
            output_schema_ref: intent.output_schema_ref.clone(),
            request_ref: intent.request_ref.clone(),
            generation: state.generation,
            incarnation: state.incarnation,
            accounted_bytes: intent.accounted_bytes,
        })
        .collect();
    debug_assert_eq!(effects.len(), intents.len());
    debug_assert!(effects.iter().all(|effect| effect.generation == state.generation));
    Ok(effects)
}

/// Lower the facade's turn into the callback outcome the extension interface
/// already defines.
pub fn lower_facade_outcome(turn: &FacadeTurn) -> super::super::CallbackOutcome {
    super::super::CallbackOutcome {
        output_refs: turn.replies.clone(),
        effects: turn.effects.clone(),
        state_ref: turn.next_state_ref.clone(),
        checkpoint_ref: None,
        health: super::super::HealthState::Healthy,
    }
}

/// The state timeout the facade schedules for a phase, when the phase declares
/// one. The timeout is fenced by the phase and the current incarnation.
pub fn state_timeout_intent(
    entry: &super::FacadePhaseEntry,
    state: &FacadeRuntimeState,
    logical_tick: u64,
) -> Option<FacadeTimerIntent> {
    let ticks = entry.state_timeout_ticks?;
    let deadline_tick = logical_tick.checked_add(ticks)?;
    Some(FacadeTimerIntent {
        timer_ref: format!("{}-{}-{}", entry.phase, state.incarnation, deadline_tick),
        phase: entry.phase.clone(),
        incarnation: state.incarnation,
        logical_tick,
        deadline_tick,
    })
}
