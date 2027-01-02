#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug)]
pub struct SchedulerChoiceDecision {
    pub index: usize,
    pub choice_sequence: u64,
    pub eligible_count: u64,
}

impl SchedulerChoiceDecision {
    pub fn apply(self, state: &mut super::SchedulerState) {
        for (index, runnable) in state.runnables.iter_mut().enumerate() {
            let Some(runnable) = runnable.as_mut() else { continue };
            if runnable.phase != super::RunnablePhase::Ready {
                continue;
            }
            if index == self.index {
                runnable.phase = super::RunnablePhase::Running;
                runnable.wait_turns = 0;
            } else {
                runnable.wait_turns = runnable.wait_turns.saturating_add(1);
            }
        }
        state.choice_sequence = self.choice_sequence;
    }
}

/// One runnable-choice request. `ready_indices`, when supplied by an owning shell, is its complete
/// Ready queue; snapshot consumers pass `None` to enumerate Ready rows directly.
#[derive(Debug, Clone, Copy)]
pub struct ChoiceInput<'a> {
    pub policy: super::SchedulerPolicy,
    pub active_generation: u64,
    pub recorded_choice: Option<&'a super::RunnableKey>,
    pub ready_indices: Option<&'a [usize]>,
}

pub fn preview_runnable_choice(
    profile: &super::super::AdmittedTimeProfile,
    state: &super::SchedulerState,
    input: ChoiceInput<'_>,
) -> Result<SchedulerChoiceDecision, super::SchedulerError> {
    let ChoiceInput {
        policy,
        active_generation,
        recorded_choice,
        ready_indices,
    } = input;
    super::guards::validate_scheduler_state(profile, state, active_generation)?;
    super::guards::validate_scheduler_policy(profile, policy)?;
    let running = super::guards::count_phase(state, super::RunnablePhase::Running)?;
    if running >= profile.max_scheduler_concurrency {
        return Err(super::SchedulerError::ConcurrencyLimitExceeded {
            running,
            maximum: profile.max_scheduler_concurrency,
        });
    }
    let ready = || {
        (0..ready_indices.map_or(state.runnables.len(), <[usize]>::len)).filter_map(|position| {
            let index = ready_indices.map_or(position, |indices| indices[position]);
            let runnable = state.runnables.get(index)?.as_ref()?;
            (runnable.phase == super::RunnablePhase::Ready && runnable.key.generation == active_generation)
                .then_some((index, runnable))
        })
    };
    let (deterministic_index, deterministic) = ready()
        .min_by(|(_, left), (_, right)| compare_ready(left, right, policy.ordering, profile.fairness_bound_turns))
        .ok_or(super::SchedulerError::NoReadyRunnable)?;
    let index = match (policy.replay, recorded_choice) {
        (super::SchedulerReplayPolicy::RecordedChoiceRequired, None) => {
            return Err(super::SchedulerError::ReplayChoiceRequired);
        }
        (super::SchedulerReplayPolicy::RecordedChoiceRequired, Some(recorded)) => {
            ready().find(|(_, runnable)| &runnable.key == recorded).map(|(index, _)| index).ok_or_else(|| {
                super::SchedulerError::UnexpectedReplayChoice(Box::new(super::ReplayChoiceMismatch {
                    expected: deterministic.key.clone(),
                    actual: recorded.clone(),
                }))
            })?
        }
        (super::SchedulerReplayPolicy::Deterministic, Some(recorded)) if recorded != &deterministic.key => {
            return Err(super::SchedulerError::UnexpectedReplayChoice(Box::new(super::ReplayChoiceMismatch {
                expected: deterministic.key.clone(),
                actual: recorded.clone(),
            })));
        }
        _ => deterministic_index,
    };
    if let Some(maximum) = profile.fairness_bound_turns {
        check_fairness_bound(maximum, policy.ordering, state, index, ready())?;
    }
    ensure_wait_turns_advance(state, index)?;
    debug_assert!(running < profile.max_scheduler_concurrency);
    debug_assert!(index < state.runnables.len());
    Ok(SchedulerChoiceDecision {
        index,
        choice_sequence: state.choice_sequence.checked_add(1).ok_or(super::SchedulerError::Overflow)?,
        eligible_count: u64::try_from(ready().count()).map_err(|_| super::SchedulerError::Overflow)?,
    })
}

fn check_fairness_bound<'a>(
    maximum: u64,
    ordering: super::SchedulerOrdering,
    state: &super::SchedulerState,
    chosen: usize,
    ready: impl Iterator<Item = (usize, &'a super::RunnableState)>,
) -> Result<(), super::SchedulerError> {
    let overdue = ready.filter(|(_, runnable)| runnable.wait_turns >= maximum).max_by(|(_, left), (_, right)| {
        left.wait_turns
            .cmp(&right.wait_turns)
            .then_with(|| compare_ready(left, right, ordering, Some(maximum)))
    });
    if let Some((_, overdue)) = overdue
        && state.runnables[chosen].as_ref().is_some_and(|runnable| runnable.wait_turns < overdue.wait_turns)
    {
        return Err(super::SchedulerError::FairnessBoundExceeded {
            key: overdue.key.clone(),
            wait_turns: overdue.wait_turns,
            maximum,
        });
    }
    Ok(())
}

/// Every Ready runnable other than the chosen one waits one more turn; none may overflow.
fn ensure_wait_turns_advance(state: &super::SchedulerState, chosen: usize) -> Result<(), super::SchedulerError> {
    for (other, runnable) in state.runnables.iter().enumerate().filter_map(|(index, slot)| {
        slot.as_ref()
            .filter(|runnable| runnable.phase == super::RunnablePhase::Ready)
            .map(|runnable| (index, runnable))
    }) {
        if other != chosen {
            runnable.wait_turns.checked_add(1).ok_or(super::SchedulerError::Overflow)?;
        }
    }
    Ok(())
}

fn compare_fairness(
    left: &super::RunnableState,
    right: &super::RunnableState,
    fairness_bound: Option<u64>,
) -> core::cmp::Ordering {
    fairness_bound.map_or(core::cmp::Ordering::Equal, |bound| {
        let is_left_due = left.wait_turns >= bound;
        let is_right_due = right.wait_turns >= bound;
        is_right_due.cmp(&is_left_due).then_with(|| {
            if is_left_due && is_right_due {
                right.wait_turns.cmp(&left.wait_turns)
            } else {
                core::cmp::Ordering::Equal
            }
        })
    })
}

fn compare_ready(
    left: &super::RunnableState,
    right: &super::RunnableState,
    ordering: super::SchedulerOrdering,
    fairness_bound: Option<u64>,
) -> core::cmp::Ordering {
    compare_fairness(left, right, fairness_bound)
        .then_with(|| match ordering {
            super::SchedulerOrdering::Fifo => left.enqueue_sequence.cmp(&right.enqueue_sequence),
            super::SchedulerOrdering::PriorityThenFifo => {
                right.priority.cmp(&left.priority).then_with(|| left.enqueue_sequence.cmp(&right.enqueue_sequence))
            }
        })
        .then_with(|| left.key.cmp(&right.key))
}
