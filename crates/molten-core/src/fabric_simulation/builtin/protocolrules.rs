// The reference extension's local protocol rules.
//
// One pure function decides which local rules a step violates. The simulation
// oracle applies it to decoded projections; every executor applies it as a
// guard to its own states. A violation is a typed invariant result, distinct
// from the normal admission errors of `ReferenceServiceIssue`.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
use crate::protocol_oracle::ProtocolSemantics;

const TRANSACTION_VERSION_MONOTONIC: &str = "transaction-version-monotonic";
const CONFLICT_DOES_NOT_MUTATE: &str = "conflict-does-not-mutate";
const LOG_OFFSETS_CONTIGUOUS: &str = "log-offsets-contiguous";
const RETENTION_FOLLOWS_REPLICATION: &str = "retention-follows-replication";
const SINGLE_AUTHORITATIVE_COMPLETION: &str = "single-authoritative-completion";
const COMPLETION_REQUIRES_CURRENT_LEASE: &str = "completion-requires-current-lease";

/// The local rules of one reference service.
pub const fn reference_rules(kind: crate::fabric::ReferenceSystemKind) -> &'static [&'static str] {
    match kind {
        crate::fabric::ReferenceSystemKind::TransactionalKeyValue => {
            &[TRANSACTION_VERSION_MONOTONIC, CONFLICT_DOES_NOT_MUTATE]
        }
        crate::fabric::ReferenceSystemKind::ReplicatedLog => &[LOG_OFFSETS_CONTIGUOUS, RETENTION_FOLLOWS_REPLICATION],
        crate::fabric::ReferenceSystemKind::DistributedScheduler => {
            &[SINGLE_AUTHORITATIVE_COMPLETION, COMPLETION_REQUIRES_CURRENT_LEASE]
        }
    }
}

fn kind_of_service(service: &str) -> Option<crate::fabric::ReferenceSystemKind> {
    [
        crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
        crate::fabric::ReferenceSystemKind::ReplicatedLog,
        crate::fabric::ReferenceSystemKind::DistributedScheduler,
    ]
    .into_iter()
    .find(|kind| kind.as_str() == service)
}

/// How a reference operation's decision classifies the transition.
pub const fn reference_transition_class(
    operation: &ReferenceServiceOperation,
    decision: ReferenceTransitionDecision,
) -> crate::protocol_oracle::TransitionClass {
    let is_recovery = matches!(
        operation,
        ReferenceServiceOperation::TransactionalKeyValue(TransactionalKeyValueOperation::Recover { .. })
            | ReferenceServiceOperation::ReplicatedLog(ReplicatedLogOperation::Recover { .. })
    );
    match decision {
        _ if is_recovery => crate::protocol_oracle::TransitionClass::Recovered,
        ReferenceTransitionDecision::Applied => crate::protocol_oracle::TransitionClass::Applied,
        ReferenceTransitionDecision::Conflict => crate::protocol_oracle::TransitionClass::Conflict,
        ReferenceTransitionDecision::Denied => crate::protocol_oracle::TransitionClass::Denied,
    }
}

/// The local rules the step from `previous` to `next` violates.
// r[impl molten.fabric_simulation.local_protocol_guards]
// r[impl molten.fabric_simulation.protocol_safety]
pub fn reference_local_violations(
    previous: Option<&ReferenceServiceState>,
    next: &ReferenceServiceState,
    class: crate::protocol_oracle::TransitionClass,
) -> Vec<&'static str> {
    let mut violations = Vec::with_capacity(2);
    let is_unchanged_required = matches!(
        class,
        crate::protocol_oracle::TransitionClass::Conflict | crate::protocol_oracle::TransitionClass::Denied
    );
    if is_unchanged_required && previous.is_some_and(|previous| previous != next) {
        violations.push(CONFLICT_DOES_NOT_MUTATE);
    }
    match (previous, next) {
        (_, ReferenceServiceState::TransactionalKeyValue(next)) => {
            let previous_version = match previous {
                Some(ReferenceServiceState::TransactionalKeyValue(previous)) => previous.version,
                Some(_) | None => next.version,
            };
            if class != crate::protocol_oracle::TransitionClass::Recovered && next.version < previous_version {
                violations.push(TRANSACTION_VERSION_MONOTONIC);
            }
        }
        (_, ReferenceServiceState::ReplicatedLog(next)) => {
            if !is_log_contiguous(next) {
                violations.push(LOG_OFFSETS_CONTIGUOUS);
            }
            let is_retention_replicated = next.retained_from == 0
                || next.replicated_through.is_some_and(|replicated| replicated >= next.retained_from);
            if !is_retention_replicated {
                violations.push(RETENTION_FOLLOWS_REPLICATION);
            }
        }
        (_, ReferenceServiceState::DistributedScheduler(next)) => {
            if class != crate::protocol_oracle::TransitionClass::Recovered
                && let Some(ReferenceServiceState::DistributedScheduler(previous)) = previous
            {
                let is_completion_kept = previous.jobs.iter().all(|(job_id, job)| {
                    job.authoritative_completion_ref.is_none()
                        || next
                            .jobs
                            .get(job_id)
                            .is_some_and(|kept| kept.authoritative_completion_ref == job.authoritative_completion_ref)
                });
                if !is_completion_kept {
                    violations.push(SINGLE_AUTHORITATIVE_COMPLETION);
                }
            }
            let is_lease_current = next.jobs.values().all(|job| {
                let is_completed = job.phase == ReferenceJobPhase::Completed;
                is_completed == job.authoritative_completion_ref.is_some()
                    && (!is_completed || (job.lease_owner.is_some() && job.lease_epoch >= 1))
            });
            if !is_lease_current {
                violations.push(COMPLETION_REQUIRES_CURRENT_LEASE);
            }
        }
    }
    debug_assert!(violations.len() <= 3);
    debug_assert!(violations.iter().all(|rule| !rule.is_empty()));
    violations
}

fn is_log_contiguous(state: &ReplicatedLogState) -> bool {
    let (Some(first), Some(last)) = (state.entries.first(), state.entries.last()) else {
        return state.next_sequence == state.retained_from;
    };
    first.sequence == state.retained_from
        && last.sequence.checked_add(1) == Some(state.next_sequence)
        && state.entries.windows(2).all(|pair| pair[0].sequence.checked_add(1) == Some(pair[1].sequence))
}

/// The independent oracle semantics of the reference services.
///
/// It decodes projected values and applies the shared local rules; a value
/// that does not decode violates every rule of its service.
// r[impl molten.fabric_simulation.oracle_independence]
#[derive(Debug, Clone, Copy, Default)]
pub struct ReferenceProtocolSemantics;

impl ProtocolSemantics for ReferenceProtocolSemantics {
    fn local_rules(&self, service: &str) -> &'static [&'static str] {
        kind_of_service(service).map_or(&[], reference_rules)
    }

    fn check_local(
        &self,
        previous: Option<&crate::protocol_oracle::ProtocolProjection>,
        next: &crate::protocol_oracle::ProtocolProjection,
    ) -> Vec<&'static str> {
        let all = self.local_rules(&next.service).to_vec();
        let Some(next_state) = decode_reference_state(&next.state) else {
            return all;
        };
        let previous_state = match previous {
            None => None,
            Some(previous) => match decode_reference_state(&previous.state) {
                Some(state) => Some(state),
                None => return all,
            },
        };
        if next_state.kind().as_str() != next.service {
            return all;
        }
        reference_local_violations(previous_state.as_ref(), &next_state, next.transition_class)
    }
}

/// A local guard violation: a typed invariant result for the shell's
/// quarantine, denial, or fail-stop policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceGuardViolation {
    pub service: crate::fabric::ReferenceSystemKind,
    pub rule: &'static str,
}

/// Guard one executor step with the shared local rules.
// r[impl molten.fabric_simulation.local_protocol_guards]
pub fn guard_reference_transition(
    previous: &ReferenceServiceState,
    operation: &ReferenceServiceOperation,
    transition: &ReferenceServiceTransition,
) -> Result<(), ReferenceGuardViolation> {
    let class = reference_transition_class(operation, transition.decision);
    match reference_local_violations(Some(previous), &transition.next, class).first() {
        None => Ok(()),
        Some(rule) => Err(ReferenceGuardViolation {
            service: transition.next.kind(),
            rule,
        }),
    }
}
