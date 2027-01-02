/// The decision the facade makes about one presented event.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FacadeEventAdmission {
    Accepted,
    Postponed {
        postponed: Vec<super::FacadePostponedEvent>,
    },
    DeadLettered {
        dead_lettered: Vec<super::FacadePostponedEvent>,
    },
}

// r[impl molten.system_extension.service_facades]
pub fn admit_facade_event(
    facade: &super::AdmittedFacadeManifest,
    state: &super::FacadeRuntimeState,
    event: &super::FacadeEvent,
) -> Result<FacadeEventAdmission, Vec<super::FacadeTurnIssue>> {
    let mut issues = Vec::new();
    if event.expected_turn_sequence != state.turn_sequence {
        issues.push(super::FacadeTurnIssue::StaleTurn {
            actual: event.expected_turn_sequence,
            expected: state.turn_sequence,
        });
    }
    if event.kind.trim().is_empty() {
        issues.push(super::FacadeTurnIssue::UnknownEvent {
            event: event.kind.clone(),
        });
    }
    if state.completed {
        issues.push(super::FacadeTurnIssue::TaskAlreadyCompleted);
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let Some(entry) = facade.phase_entry(&state.phase) else {
        return Err(vec![super::FacadeTurnIssue::UndeclaredPhase {
            phase: state.phase.clone(),
        }]);
    };
    debug_assert_eq!(event.expected_turn_sequence, state.turn_sequence);
    debug_assert!(!state.completed);
    if entry.legal_events.iter().any(|legal| legal == &event.kind) {
        return Ok(FacadeEventAdmission::Accepted);
    }
    if entry.postponable_events.iter().any(|postponable| postponable == &event.kind) {
        let bound = entry.postponement_bound.unwrap_or(0);
        let is_full = match u64::try_from(state.postponed.len()) {
            Ok(postponed_count) => postponed_count >= bound,
            // A postponement queue longer than `u64` can count is past every bound.
            Err(_) => true,
        };
        let postponed_event = super::FacadePostponedEvent {
            kind: event.kind.clone(),
            payload_ref: event.payload_ref.clone(),
            logical_tick: event.logical_tick,
        };
        if is_full {
            return Ok(FacadeEventAdmission::DeadLettered {
                dead_lettered: vec![postponed_event],
            });
        }
        let mut postponed = state.postponed.clone();
        postponed.push(postponed_event);
        return Ok(FacadeEventAdmission::Postponed { postponed });
    }
    Err(vec![super::FacadeTurnIssue::IllegalEventForPhase {
        phase: state.phase.clone(),
        event: event.kind.clone(),
    }])
}

/// A timer that fired and asks the facade whether it may still act.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeTimerDelivery {
    pub timer_ref: String,
    pub phase: String,
    pub incarnation: super::super::Incarnation,
    pub logical_tick: u64,
}

/// Admit a fired timer against the current state.
///
/// A timer scheduled by an earlier phase or an earlier incarnation cannot act
/// on the current state or on a replacement instance.
pub fn admit_facade_timer(
    facade: &super::AdmittedFacadeManifest,
    state: &super::FacadeRuntimeState,
    delivery: &FacadeTimerDelivery,
) -> Result<(), Vec<super::FacadeTurnIssue>> {
    let mut issues = Vec::new();
    if delivery.phase != state.phase || delivery.incarnation != state.incarnation {
        issues.push(super::FacadeTurnIssue::StaleTimer {
            timer_ref: delivery.timer_ref.clone(),
            phase: delivery.phase.clone(),
            incarnation: delivery.incarnation,
        });
    }
    if facade.phase_entry(&delivery.phase).is_none() {
        issues.push(super::FacadeTurnIssue::UndeclaredPhase {
            phase: delivery.phase.clone(),
        });
    }
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}
