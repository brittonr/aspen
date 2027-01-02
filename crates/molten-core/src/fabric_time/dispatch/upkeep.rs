//! Generation cleanup and bounded terminal-history reclamation.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub fn cleanup_scheduler_generation(
    state: &super::SchedulerState,
    generation: u64,
) -> Result<super::SchedulerState, super::SchedulerError> {
    let mut next = state.clone();
    cleanup_scheduler_generation_in_place(&mut next, generation)?;
    Ok(next)
}

// r[impl molten.audit_f11.retention]
// r[impl molten.audit_f11.atomicity]
pub fn cleanup_scheduler_generation_in_place(
    state: &mut super::SchedulerState,
    generation: u64,
) -> Result<(), super::SchedulerError> {
    let affected = u64::try_from(
        state
            .runnables
            .iter()
            .flatten()
            .filter(|runnable| runnable.key.generation == generation && runnable.terminal_sequence.is_none())
            .count(),
    )
    .map_err(|_| super::SchedulerError::Overflow)?;
    let before_seq = state.next_terminal_sequence;
    state.next_terminal_sequence.checked_add(affected).ok_or(super::SchedulerError::Overflow)?;
    for runnable in state.runnables.iter_mut().flatten() {
        if runnable.key.generation == generation && runnable.terminal_sequence.is_none() {
            runnable.phase = super::RunnablePhase::Cancelled;
            runnable.terminal_sequence = Some(state.next_terminal_sequence);
            state.next_terminal_sequence = state.next_terminal_sequence.saturating_add(1);
        }
    }
    reclaim_terminal_history(state);
    debug_assert_eq!(state.next_terminal_sequence, before_seq.saturating_add(affected));
    debug_assert!(
        state
            .runnables
            .iter()
            .flatten()
            .all(|runnable| runnable.key.generation != generation || runnable.terminal_sequence.is_some())
    );
    Ok(())
}

// Terminal positions are unique and contiguous. Keeping the last admitted window
// reclaims oldest terminals in one pass without moving any occupied slot.
pub(super) fn reclaim_terminal_history(state: &mut super::SchedulerState) {
    let oldest_retained = state.next_terminal_sequence.saturating_sub(state.terminal_retention_cap);
    for slot in &mut state.runnables {
        if slot
            .as_ref()
            .and_then(|runnable| runnable.terminal_sequence)
            .is_some_and(|sequence| sequence < oldest_retained)
        {
            *slot = None;
        }
    }
}
