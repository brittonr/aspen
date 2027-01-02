/// A validated command, staged without changing scheduler state or allocating a snapshot.
/// Apply only to the state and command used for preview, without intervening mutation.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug)]
pub struct SchedulerCommandDecision {
    pub action: super::SchedulerAction,
    index: Option<usize>,
    new_index: Option<usize>,
    occurrence: u64,
    phase: Option<super::RunnablePhase>,
    priority: Option<i32>,
    enqueue: Option<u64>,
    terminal: Option<u64>,
}

impl SchedulerCommandDecision {
    /// The runnable-table position the command occupies in the previewed state.
    pub fn occurrence_index(&self) -> u64 {
        self.occurrence
    }

    fn slot(&self, state: &super::SchedulerState) -> usize {
        self.index.or(self.new_index).unwrap_or(state.runnables.len())
    }

    pub fn usage_change(&self, state: &super::SchedulerState) -> (i64, i64) {
        let before = self.index.and_then(|index| state.runnables[index].as_ref().map(|runnable| runnable.phase));
        let active = |phase| match phase {
            Some(super::RunnablePhase::Ready | super::RunnablePhase::Running | super::RunnablePhase::Blocked) => 1,
            Some(super::RunnablePhase::Completed | super::RunnablePhase::Cancelled) | None => 0,
        };
        let ready = |phase| i64::from(phase == Some(super::RunnablePhase::Ready));
        match self.phase {
            Some(after) => (active(Some(after)) - active(before), ready(Some(after)) - ready(before)),
            None => (0, 0),
        }
    }

    pub fn apply(self, state: &mut super::SchedulerState, command: super::SchedulerCommand) -> super::SchedulerAction {
        let index = self.slot(state);
        debug_assert!(index <= state.runnables.len());
        if let Some(phase) = self.phase {
            if let Some(runnable) = self.index.and_then(|index| state.runnables[index].as_mut()) {
                runnable.phase = phase;
                if let Some(priority) = self.priority {
                    runnable.priority = priority;
                    runnable.wait_turns = 0;
                }
                if let Some(sequence) = self.enqueue {
                    runnable.enqueue_sequence = sequence;
                }
                runnable.terminal_sequence = self.terminal;
            } else if let super::SchedulerCommand::Wake { key, priority } = command {
                state.highest_occurrence_sequence = key.occurrence_sequence;
                let runnable = Some(super::RunnableState {
                    key,
                    priority,
                    enqueue_sequence: state.next_enqueue_sequence,
                    wait_turns: 0,
                    phase,
                    terminal_sequence: None,
                });
                if index == state.runnables.len() {
                    state.runnables.push(runnable);
                } else {
                    state.runnables[index] = runnable;
                }
            }
            if self.enqueue.is_some() {
                state.next_enqueue_sequence = state.next_enqueue_sequence.saturating_add(1);
            }
            if self.terminal.is_some() {
                state.next_terminal_sequence = state.next_terminal_sequence.saturating_add(1);
                super::upkeep::reclaim_terminal_history(state);
            }
        }
        debug_assert!(self.phase.is_none() || index < state.runnables.len());
        self.action
    }
}

/// The phase change one admitted command makes to its runnable.
struct PhaseChange {
    phase: super::RunnablePhase,
    action: super::SchedulerAction,
    priority: Option<i32>,
    should_enqueue: bool,
}

/// A command either leaves state unchanged with an action or makes one phase change.
#[octet::sealed_enum]
enum CommandStep {
    Unchanged(super::SchedulerAction),
    Change(PhaseChange),
}

// r[impl molten.audit_f09.resume]
// r[impl molten.audit_f09.ordering]
// r[impl molten.audit_f10.queue]
// r[impl molten.audit_f10.atomicity]
// r[impl molten.audit_f11.freshness]
// r[impl molten.audit_f11.atomicity]
pub fn preview_scheduler_command(
    profile: &super::super::AdmittedTimeProfile,
    policy: super::SchedulerPolicy,
    state: &super::SchedulerState,
    active_generation: u64,
    command: &super::SchedulerCommand,
) -> Result<SchedulerCommandDecision, super::SchedulerError> {
    super::guards::validate_scheduler_state(profile, state, active_generation)?;
    super::guards::validate_scheduler_policy(profile, policy)?;
    let key = super::guards::command_key(command);
    super::validate_runnable_key(key)?;
    let index = state.runnables.iter().position(|slot| slot.as_ref().is_some_and(|runnable| &runnable.key == key));
    if key.generation != active_generation {
        return unchanged(super::SchedulerAction::DiscardedStaleGeneration, index, state);
    }
    let before = index.and_then(|index| state.runnables[index].as_ref().map(|runnable| runnable.phase));
    let change = match stage_phase(profile, policy, state, before, command)? {
        CommandStep::Unchanged(action) => return unchanged(action, index, state),
        CommandStep::Change(change) => change,
    };
    if change.should_enqueue {
        state.next_enqueue_sequence.checked_add(1).ok_or(super::SchedulerError::Overflow)?;
    }
    let is_terminal = matches!(change.phase, super::RunnablePhase::Completed | super::RunnablePhase::Cancelled);
    if is_terminal {
        state.next_terminal_sequence.checked_add(1).ok_or(super::SchedulerError::Overflow)?;
    }
    let new_index = if index.is_none() {
        let slot = state.runnables.iter().position(Option::is_none).unwrap_or(state.runnables.len());
        let physical_bound = profile.max_runnables.checked_mul(2).ok_or(super::SchedulerError::Overflow)?;
        if u64::try_from(slot).map_err(|_| super::SchedulerError::Overflow)? >= physical_bound {
            return unchanged(super::guards::overload_action(policy), index, state);
        }
        Some(slot)
    } else {
        None
    };
    debug_assert_eq!(key.generation, active_generation);
    debug_assert!(index.is_some() || new_index.is_some());
    Ok(SchedulerCommandDecision {
        action: change.action,
        index,
        new_index,
        occurrence: occurrence(index.or(new_index), state)?,
        phase: Some(change.phase),
        priority: change.priority,
        enqueue: change.should_enqueue.then_some(state.next_enqueue_sequence),
        terminal: is_terminal.then_some(state.next_terminal_sequence),
    })
}

/// Classifies the command against the runnable's current phase, failing closed on an illegal
/// transition and returning an unchanged action when ready or active capacity is exhausted.
fn stage_phase(
    profile: &super::super::AdmittedTimeProfile,
    policy: super::SchedulerPolicy,
    state: &super::SchedulerState,
    before: Option<super::RunnablePhase>,
    command: &super::SchedulerCommand,
) -> Result<CommandStep, super::SchedulerError> {
    let key = super::guards::command_key(command);
    let change = |phase, action, priority, should_enqueue| {
        CommandStep::Change(PhaseChange {
            phase,
            action,
            priority,
            should_enqueue,
        })
    };
    let step = match command {
        super::SchedulerCommand::Wake { priority, .. } => {
            if before.is_some() && before != Some(super::RunnablePhase::Blocked) {
                return Err(super::SchedulerError::DuplicateRunnable(key.clone()));
            }
            if before.is_none() && key.occurrence_sequence <= state.highest_occurrence_sequence {
                return Err(super::SchedulerError::StaleOccurrence {
                    highest: state.highest_occurrence_sequence,
                    actual: key.occurrence_sequence,
                });
            }
            if let Some(action) = super::guards::ready_overload_action(profile, policy, state, before.is_none())? {
                return Ok(CommandStep::Unchanged(action));
            }
            change(super::RunnablePhase::Ready, super::SchedulerAction::Woken, Some(*priority), true)
        }
        super::SchedulerCommand::Yield { .. } => {
            require_phase(command, before, super::RunnablePhase::Running)?;
            if let Some(action) = super::guards::ready_overload_action(profile, policy, state, false)? {
                return Ok(CommandStep::Unchanged(action));
            }
            change(super::RunnablePhase::Ready, super::SchedulerAction::Yielded, None, true)
        }
        super::SchedulerCommand::Block { .. } => {
            if !matches!(before, Some(super::RunnablePhase::Ready | super::RunnablePhase::Running)) {
                require_phase(command, before, super::RunnablePhase::Running)?;
            }
            change(super::RunnablePhase::Blocked, super::SchedulerAction::Blocked, None, false)
        }
        super::SchedulerCommand::Complete { .. } => {
            require_phase(command, before, super::RunnablePhase::Running)?;
            change(super::RunnablePhase::Completed, super::SchedulerAction::Completed, None, false)
        }
        super::SchedulerCommand::Cancel { .. } => {
            if !matches!(
                before,
                Some(super::RunnablePhase::Ready | super::RunnablePhase::Running | super::RunnablePhase::Blocked)
            ) {
                require_phase(command, before, super::RunnablePhase::Ready)?;
            }
            change(super::RunnablePhase::Cancelled, super::SchedulerAction::Cancelled, None, false)
        }
    };
    debug_assert!(!matches!(step, CommandStep::Change(ref c) if before == Some(c.phase)));
    debug_assert!(!matches!(step, CommandStep::Change(ref c) if c.phase == super::RunnablePhase::Running));
    Ok(step)
}

fn unchanged(
    action: super::SchedulerAction,
    index: Option<usize>,
    state: &super::SchedulerState,
) -> Result<SchedulerCommandDecision, super::SchedulerError> {
    Ok(SchedulerCommandDecision {
        action,
        index,
        new_index: None,
        occurrence: occurrence(index, state)?,
        phase: None,
        priority: None,
        enqueue: None,
        terminal: None,
    })
}

fn occurrence(slot: Option<usize>, state: &super::SchedulerState) -> Result<u64, super::SchedulerError> {
    u64::try_from(slot.unwrap_or(state.runnables.len())).map_err(|_| super::SchedulerError::Overflow)
}

fn require_phase(
    command: &super::SchedulerCommand,
    actual: Option<super::RunnablePhase>,
    expected: super::RunnablePhase,
) -> Result<(), super::SchedulerError> {
    let key = super::guards::command_key(command);
    let actual = actual.ok_or_else(|| super::SchedulerError::UnknownRunnable(key.clone()))?;
    if actual != expected {
        return Err(super::SchedulerError::InvalidPhase {
            key: key.clone(),
            expected,
            actual,
        });
    }
    Ok(())
}
