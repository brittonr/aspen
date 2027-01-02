//! Live and recorded clock and random effects over the deterministic counters.

use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const RANDOM_XORSHIFT_RIGHT_A: u32 = 12;
const RANDOM_XORSHIFT_LEFT_B: u32 = 25;
const RANDOM_XORSHIFT_RIGHT_C: u32 = 27;
const RANDOM_XORSHIFT_MULTIPLIER: u64 = 0x2545_F491_4F6C_DD1D;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeRecordedEffectTransition {
    pub after: RuntimeSnapshot,
    pub response: RuntimeEvent,
}

struct EffectResponseSpec {
    effect: RuntimeEffect,
    actor: String,
    sequence: u64,
    upper: Option<u64>,
    value: u64,
}

fn effect_response(spec: EffectResponseSpec) -> RuntimeEvent {
    RuntimeEvent::EffectResponse {
        effect: spec.effect,
        actor: spec.actor,
        sequence: spec.sequence,
        upper: spec.upper,
        value: spec.value,
    }
}

struct RandomStepInput {
    rng_state: u64,
    upper: u64,
}

/// One step of the deterministic xorshift64* profile; not cryptographic and not ambient entropy.
fn deterministic_random_step(input: RandomStepInput) -> (u64, u64) {
    let mut next_state = input.rng_state;
    next_state ^= next_state >> RANDOM_XORSHIFT_RIGHT_A;
    next_state ^= next_state << RANDOM_XORSHIFT_LEFT_B;
    next_state ^= next_state >> RANDOM_XORSHIFT_RIGHT_C;
    let mixed = next_state.wrapping_mul(RANDOM_XORSHIFT_MULTIPLIER);
    let value = if input.upper == 0 { 0 } else { mixed % input.upper };
    (next_state, value)
}

/// The successor of a runtime counter, or a typed failure when the successor would reach
/// `u64::MAX`.
///
/// `RuntimeSnapshot::validate_for_restore` rejects an exhausted counter, so a live or replayed
/// transition must never produce one: every committed snapshot stays restorable.
pub(crate) fn next_restorable_counter(current: u64, counter: &str) -> Result<u64> {
    current.checked_add(1).filter(|next| *next < u64::MAX).ok_or_else(|| {
        KernelError::Effect(format!(
            "runtime {counter} is exhausted; advancing past {current} would leave an unrestorable snapshot"
        ))
    })
}

struct RandomRangeCheck {
    upper: u64,
    value: u64,
}

/// The admitted random value range is `0..upper`; an empty range admits no value.
fn validate_random_value(check: RandomRangeCheck) -> Result<()> {
    if check.value < check.upper {
        return Ok(());
    }
    Err(KernelError::Effect(format!(
        "random effect value {} is outside the admitted range 0..{}",
        check.value, check.upper
    )))
}

struct RecordedClockInput<'a> {
    actor: &'a str,
    sequence: u64,
    upper: Option<u64>,
    value: u64,
}

fn recorded_clock(before: &RuntimeSnapshot, input: RecordedClockInput<'_>) -> Result<RuntimeRecordedEffectTransition> {
    if input.value < before.logical_time {
        return Err(KernelError::Effect(format!(
            "recorded clock value {} regresses logical time {}",
            input.value, before.logical_time
        )));
    }
    let mut after = before.clone();
    after.logical_time = next_restorable_counter(input.value, "logical time")?;
    debug_assert!(input.value >= before.logical_time);
    debug_assert!(after.logical_time > input.value);
    Ok(RuntimeRecordedEffectTransition {
        after,
        response: effect_response(EffectResponseSpec {
            effect: RuntimeEffect::Clock,
            actor: input.actor.to_string(),
            sequence: input.sequence,
            upper: input.upper,
            value: input.value,
        }),
    })
}

struct RecordedRandomInput<'a> {
    actor: &'a str,
    sequence: u64,
    upper: u64,
    value: u64,
}

fn recorded_random(
    before: &RuntimeSnapshot,
    input: RecordedRandomInput<'_>,
) -> Result<RuntimeRecordedEffectTransition> {
    validate_random_value(RandomRangeCheck {
        upper: input.upper,
        value: input.value,
    })?;
    let mut after = before.clone();
    let (next_state, _ignored_local_value) = deterministic_random_step(RandomStepInput {
        rng_state: after.rng_state,
        upper: input.upper,
    });
    after.rng_state = next_state;
    debug_assert!(input.value < input.upper);
    debug_assert!(input.upper > 0);
    Ok(RuntimeRecordedEffectTransition {
        after,
        response: effect_response(EffectResponseSpec {
            effect: RuntimeEffect::Random,
            actor: input.actor.to_string(),
            sequence: input.sequence,
            upper: Some(input.upper),
            value: input.value,
        }),
    })
}

// r[impl molten.runtime_state_machine_proof.turn_commit_delta]
// r[impl molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
pub fn recorded_effect_response_transition(
    before: &RuntimeSnapshot,
    request: &RuntimeEvent,
    value: u64,
) -> Result<RuntimeRecordedEffectTransition> {
    match request {
        RuntimeEvent::EffectRequest {
            effect: RuntimeEffect::Clock,
            actor,
            sequence,
            upper,
        } => recorded_clock(before, RecordedClockInput {
            actor,
            sequence: *sequence,
            upper: *upper,
            value,
        }),
        RuntimeEvent::EffectRequest {
            effect: RuntimeEffect::Random,
            actor,
            sequence,
            upper: Some(upper),
        } => recorded_random(before, RecordedRandomInput {
            actor,
            sequence: *sequence,
            upper: *upper,
            value,
        }),
        RuntimeEvent::EffectRequest {
            effect: RuntimeEffect::Random,
            upper: None,
            ..
        } => Err(KernelError::Effect("recorded random effect request missing upper bound".into())),
        RuntimeEvent::MessageDelivered { .. }
        | RuntimeEvent::ObserveRegistered { .. }
        | RuntimeEvent::AssertionObserved { .. }
        | RuntimeEvent::AssertionCommitted { .. }
        | RuntimeEvent::AssertionRetracted { .. }
        | RuntimeEvent::AssertionRetractionObserved { .. }
        | RuntimeEvent::FacetCreated { .. }
        | RuntimeEvent::FacetStopped { .. }
        | RuntimeEvent::FacetStopHandlerRan { .. }
        | RuntimeEvent::EffectResponse { .. }
        | RuntimeEvent::AdmissionDecision { .. }
        | RuntimeEvent::TurnRolledBack { .. }
        | RuntimeEvent::TurnCommitted { .. } => {
            Err(KernelError::Effect("recorded effect response requires an effect request".into()))
        }
    }
}

impl RuntimeState {
    /// Answer a live clock effect. The sequence and logical time both advance through checked
    /// restorable counters before either is written, so an exhausted counter fails without a
    /// partial state change.
    pub(crate) fn local_clock_events(&mut self, actor: &str) -> Result<Vec<RuntimeEvent>> {
        let sequence = self.effect_sequence;
        let next_sequence = next_restorable_counter(sequence, "effect sequence")?;
        let value = self.logical_time;
        let next_logical_time = next_restorable_counter(value, "logical time")?;
        self.effect_sequence = next_sequence;
        self.logical_time = next_logical_time;
        debug_assert!(self.effect_sequence > sequence);
        debug_assert!(self.logical_time > value);
        let request = RuntimeEvent::EffectRequest {
            effect: RuntimeEffect::Clock,
            actor: actor.to_string(),
            sequence,
            upper: None,
        };
        Ok(vec![
            request,
            effect_response(EffectResponseSpec {
                effect: RuntimeEffect::Clock,
                actor: actor.to_string(),
                sequence,
                upper: None,
                value,
            }),
        ])
    }

    /// Answer a live random effect from the seeded stream. The value range is `0..upper`, the
    /// same range a recorded response must satisfy, so every live answer replays.
    pub(crate) fn local_random_events(&mut self, actor: &str, upper: u64) -> Result<Vec<RuntimeEvent>> {
        let sequence = self.effect_sequence;
        let next_sequence = next_restorable_counter(sequence, "effect sequence")?;
        let (next_state, value) = deterministic_random_step(RandomStepInput {
            rng_state: self.rng_state,
            upper,
        });
        validate_random_value(RandomRangeCheck { upper, value })?;
        self.effect_sequence = next_sequence;
        self.rng_state = next_state;
        debug_assert!(self.effect_sequence > sequence);
        debug_assert!(value < upper);
        let request = RuntimeEvent::EffectRequest {
            effect: RuntimeEffect::Random,
            actor: actor.to_string(),
            sequence,
            upper: Some(upper),
        };
        Ok(vec![
            request,
            effect_response(EffectResponseSpec {
                effect: RuntimeEffect::Random,
                actor: actor.to_string(),
                sequence,
                upper: Some(upper),
                value,
            }),
        ])
    }

    /// Begin a recorded effect: allocate its sequence through the checked restorable counter and
    /// return the request, or `None` for a dataspace turn.
    pub fn begin_effect_for_step(&mut self, step: &RuntimeStep) -> Result<Option<RuntimeEvent>> {
        let (effect, actor, upper) = match step {
            RuntimeStep::Clock { actor } => (RuntimeEffect::Clock, actor, None),
            RuntimeStep::Random { actor, upper } => (RuntimeEffect::Random, actor, Some(*upper)),
            RuntimeStep::Send { .. }
            | RuntimeStep::Observe { .. }
            | RuntimeStep::Assert { .. }
            | RuntimeStep::Retract { .. } => {
                return Ok(None);
            }
        };
        let sequence = self.effect_sequence;
        self.effect_sequence = next_restorable_counter(sequence, "effect sequence")?;
        debug_assert!(self.effect_sequence > sequence);
        debug_assert!(self.effect_sequence < u64::MAX);
        Ok(Some(RuntimeEvent::EffectRequest {
            effect,
            actor: actor.clone(),
            sequence,
            upper,
        }))
    }

    pub fn apply_recorded_effect_response(&mut self, request: &RuntimeEvent, value: u64) -> Result<RuntimeEvent> {
        let transition = recorded_effect_response_transition(&self.snapshot(), request, value)?;
        self.overwrite_from_snapshot(transition.after);
        Ok(transition.response)
    }
}
