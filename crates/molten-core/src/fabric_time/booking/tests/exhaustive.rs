//! Bounded exhaustive exploration of reserve/stale/release command sequences.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy)]
#[octet::sealed_enum]
enum ConservationCommand {
    Reserve(usize),
    Expire(usize, ConservationFact),
}

#[derive(Debug, Clone, Copy)]
#[octet::sealed_enum]
enum ConservationFact {
    None,
    ObservedStop,
    FencingTakeover,
    Unadmitted,
}

const CONSERVATION_JOBS: [(&str, u64, u64); 3] = [("job-x", 1, 512), ("job-y", 2, 1_024), ("job-z", 1, 1_536)];
const CONSERVATION_DEPTH: usize = 4;
const CONSERVATION_FACTS: [ConservationFact; 4] = [
    ConservationFact::None,
    ConservationFact::ObservedStop,
    ConservationFact::FencingTakeover,
    ConservationFact::Unadmitted,
];

fn conservation_commands() -> Vec<ConservationCommand> {
    (0..CONSERVATION_JOBS.len())
        .flat_map(|job| {
            core::iter::once(ConservationCommand::Reserve(job))
                .chain(CONSERVATION_FACTS.map(|fact| ConservationCommand::Expire(job, fact)))
        })
        .collect()
}

fn conservation_fact(job: &str, fact: ConservationFact) -> Option<EnforcementFact> {
    match fact {
        ConservationFact::None => None,
        ConservationFact::ObservedStop => Some(EnforcementFact::ObservedStop {
            observation_ref: reference(job),
        }),
        ConservationFact::FencingTakeover => Some(EnforcementFact::FencingTakeover {
            authority_ref: reference(job),
        }),
        ConservationFact::Unadmitted => Some(EnforcementFact::ObservedStop {
            observation_ref: job.to_string(),
        }),
    }
}

fn assert_capacity_conserved(initial: &ReservationState_, current: &ReservationState_, trace: &[ConservationCommand]) {
    let held = current.reservations.iter().filter(|record| record.state != ReservationState::Released);
    let (mut held_units, mut held_bytes) = (0_u64, 0_u64);
    for record in held.clone() {
        held_units += record.requirements.units;
        held_bytes += record.requirements.bytes;
    }
    assert_eq!(current.pool.reserved_units, held_units, "{trace:?}");
    assert_eq!(current.pool.reserved_bytes, held_bytes, "{trace:?}");
    assert_eq!(current.pool.allocated_units, held_units, "{trace:?}");
    assert_eq!(current.pool.allocated_bytes, held_bytes, "{trace:?}");
    for original in &initial.workers {
        let (mut worker_units, mut worker_bytes) = (0_u64, 0_u64);
        for record in held.clone().filter(|record| record.worker_id == original.worker_id) {
            worker_units += record.requirements.units;
            worker_bytes += record.requirements.bytes;
        }
        let now = worker(current, &original.worker_id);
        assert_eq!(now.units + worker_units, original.units, "{} units {trace:?}", original.worker_id);
        assert_eq!(now.bytes + worker_bytes, original.bytes, "{} bytes {trace:?}", original.worker_id);
    }
}

/// Checks one reached state: capacity is conserved and draining every held reservation with an
/// admitted fact returns all capacity.
fn check_reached_state(initial: &ReservationState_, current: &ReservationState_, trace: &[ConservationCommand]) {
    assert_capacity_conserved(initial, current, trace);
    let mut drained = current.clone();
    for record in current.reservations.iter().filter(|record| record.state != ReservationState::Released) {
        drained = expire_reservation(&drained, &expiry(&record.job_id, Some(EnforcementFact::NonExternalWork)))
            .expect("held reservation releases")
            .next;
    }
    assert_eq!(drained.workers, initial.workers, "{trace:?}");
    assert_eq!(drained.pool, initial.pool, "{trace:?}");
}

fn apply_conservation_command(
    current: &ReservationState_,
    command: ConservationCommand,
    trace: &[ConservationCommand],
) -> ReservationState_ {
    match command {
        ConservationCommand::Reserve(job) => {
            let (job_id, units, bytes) = CONSERVATION_JOBS[job];
            let transition = apply_reservation(current, &request(job_id, ResourceRequirements { units, bytes }))
                .expect("valid request");
            if transition.outcome == ReservationOutcome::Rejected {
                assert_eq!(&transition.next, current, "rejection preserves state {trace:?}");
            }
            transition.next
        }
        ConservationCommand::Expire(job, fact) => {
            let job_id = CONSERVATION_JOBS[job].0;
            let before = current.reservations.iter().find(|record| record.job_id == job_id).map(|record| record.state);
            match expire_reservation(current, &expiry(job_id, conservation_fact(job_id, fact))) {
                Ok(transition) => {
                    let is_released =
                        matches!(fact, ConservationFact::ObservedStop | ConservationFact::FencingTakeover);
                    assert_eq!(transition.outcome == ExpiryOutcome::Released, is_released, "{trace:?}");
                    transition.next
                }
                Err(ExpiryIssue::UnknownJob(_)) => {
                    assert_eq!(before, None);
                    current.clone()
                }
                Err(ExpiryIssue::AlreadyReleased(_)) => {
                    assert_eq!(before, Some(ReservationState::Released));
                    current.clone()
                }
                Err(issue) => panic!("unexpected expiry issue {issue:?} after {trace:?}"),
            }
        }
    }
}

/// One explored state on the depth-first stack and the index of its next command to try.
struct ConservationFrame {
    state: ReservationState_,
    next_command: usize,
}

/// Depth-first, pre-order exploration of every command sequence up to `CONSERVATION_DEPTH`,
/// visiting states in the same order as a recursive walk. Returns the number of states checked.
fn explore_conservation(initial: &ReservationState_, commands: &[ConservationCommand]) -> usize {
    let mut trace = Vec::with_capacity(CONSERVATION_DEPTH);
    let mut stack = Vec::with_capacity(CONSERVATION_DEPTH + 1);
    check_reached_state(initial, initial, &trace);
    let mut explored = 1_usize;
    stack.push(ConservationFrame {
        state: initial.clone(),
        next_command: 0,
    });
    while let Some(frame) = stack.last_mut() {
        if trace.len() == CONSERVATION_DEPTH || frame.next_command == commands.len() {
            stack.pop();
            trace.pop();
            continue;
        }
        let command = commands[frame.next_command];
        frame.next_command += 1;
        let next = apply_conservation_command(&frame.state, command, &trace);
        trace.push(command);
        check_reached_state(initial, &next, &trace);
        explored += 1;
        stack.push(ConservationFrame {
            state: next,
            next_command: 0,
        });
    }
    debug_assert!(trace.is_empty());
    debug_assert!(explored >= 1);
    explored
}

/// Bounded exhaustive property: every reserve/stale/release interleaving over three jobs conserves
/// pool and per-worker capacity, never double-credits, and can always be drained back to the
/// initial state.
// r[verify molten.fabric_time.reservation_stale_release_and_worker_conservation]
#[test]
fn capacity_is_conserved_over_every_bounded_command_sequence() {
    let initial = state();
    let commands = conservation_commands();
    let explored = explore_conservation(&initial, &commands);
    assert!(explored > 10_000, "explored {explored} states");
}
