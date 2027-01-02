#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod exercise;

pub use exercise::drill_committed_listener_case;

use super::*;

pub(super) const SUBSCRIBER_PUBLISHED_REVISION: u64 = 2;
pub(super) const SUBSCRIBER_PUBLISHED_TICK: u64 = 2;

pub fn validate_committed_listener_case(case: &CommittedSubscriberCase) -> Vec<ChaosError> {
    let mut issues = Vec::with_capacity(6);
    for (field, is_invalid) in [
        ("case-id", case.case_id.is_empty()),
        ("phase", case.phase != FaultPhase::BeforeResponse),
        ("service-id", case.service_id.is_empty()),
        ("stream-epoch", case.stream_epoch == 0),
        ("event-count", !(2..=64).contains(&case.event_count)),
        ("buffer-bound", case.buffer_bound == 0 || case.buffer_bound >= case.event_count),
    ] {
        if is_invalid {
            issues.push(ChaosError::SubscriberInvalidCase(field));
        }
    }
    issues
}

pub fn evaluate_committed_listener(
    case: &CommittedSubscriberCase,
    observation: Option<CommittedSubscriberSighting>,
) -> CommittedSubscriberResult {
    let diagnostics = listener_diagnostics(case, observation.as_ref());
    CommittedSubscriberResult {
        observation,
        disposition: if diagnostics.is_empty() {
            ConformanceDisposition::Passed
        } else {
            ConformanceDisposition::Failed
        },
        diagnostics,
    }
}

// Borrowed revalidation keeps oversized untrusted evidence from being cloned by receipt validation.
pub(super) fn listener_diagnostics(
    case: &CommittedSubscriberCase,
    observation: Option<&CommittedSubscriberSighting>,
) -> Vec<ChaosError> {
    let mut issues = validate_committed_listener_case(case);
    if !issues.is_empty() {
        return issues;
    }
    let Some(observation) = observation else {
        issues.push(ChaosError::ObservationMissing(case.case_id.clone()));
        return issues;
    };
    let Ok(event_count) = usize::try_from(case.event_count) else {
        issues.push(ChaosError::SubscriberInvalidCase("event-count"));
        return issues;
    };
    let Ok(buffer_bound) = usize::try_from(case.buffer_bound) else {
        issues.push(ChaosError::SubscriberInvalidCase("buffer-bound"));
        return issues;
    };
    for (field, is_invalid) in [
        ("published-bound", observation.published.len() != event_count),
        ("pre-restart-bound", observation.delivered_before_restart.len() != buffer_bound),
        ("post-restart-bound", observation.delivered_after_restart.len() != event_count),
        ("deduplicated-bound", observation.deduplicated.len() != event_count),
    ] {
        if is_invalid {
            issues.push(ChaosError::SubscriberObservationMismatch(field));
        }
    }
    if !issues.is_empty() {
        return issues;
    }
    debug_assert_eq!(observation.published.len(), event_count);
    debug_assert_eq!(observation.delivered_before_restart.len(), buffer_bound);
    validate_bindings(case, observation, &mut issues);
    validate_published(case, observation, &mut issues);
    if observation.delivered_before_restart != observation.published[..buffer_bound] {
        issues.push(ChaosError::SubscriberObservationMismatch("pre-restart-prefix"));
    }
    if observation.delivered_after_restart != observation.published {
        issues.push(ChaosError::SubscriberObservationMismatch("post-restart-sequence"));
    }
    // With an exact replayed prefix and complete resumed sequence, the unique sequence must be
    // published.
    if observation.deduplicated != observation.published {
        issues.push(ChaosError::SubscriberObservationMismatch("deduplicated-sequence"));
    }
    issues
}

fn validate_bindings(
    case: &CommittedSubscriberCase,
    observation: &CommittedSubscriberSighting,
    issues: &mut Vec<ChaosError>,
) {
    if observation.case_id != case.case_id || observation.phase != case.phase {
        issues.push(ChaosError::SubscriberObservationMismatch("case-binding"));
    }
    if observation.restart_count != 1 {
        issues.push(ChaosError::SubscriberObservationMismatch("restart-count"));
    }
    let checkpoint = &observation.checkpoint_before;
    let is_checkpoint_bound = checkpoint.service_id == case.service_id && checkpoint.stream_epoch == case.stream_epoch;
    let is_checkpoint_initial = checkpoint.revision == 1 && checkpoint.ordinal == 1;
    if !is_checkpoint_bound || !is_checkpoint_initial {
        issues.push(ChaosError::SubscriberObservationMismatch("checkpoint-binding"));
    }
    if observation.checkpoint_after_restart != observation.checkpoint_before {
        issues.push(ChaosError::SubscriberObservationMismatch("acknowledged-checkpoint"));
    }
}

fn validate_published(
    case: &CommittedSubscriberCase,
    observation: &CommittedSubscriberSighting,
    issues: &mut Vec<ChaosError>,
) {
    let payload_ref = reference("committed-subscriber:published-payload");
    for (event, ordinal) in observation.published.iter().zip(0..case.event_count) {
        let is_stream_match = event.service_id == case.service_id
            && event.stream_epoch == case.stream_epoch
            && event.revision == SUBSCRIBER_PUBLISHED_REVISION;
        let is_payload_match = event.ordinal == ordinal
            && event.payload_ref == payload_ref
            && event.committed_at_tick == SUBSCRIBER_PUBLISHED_TICK;
        if !is_stream_match
            || !is_payload_match
            || event.event_ref != crate::committed_stream::sealed_change_digest(event)
        {
            issues.push(ChaosError::SubscriberObservationMismatch("published-event"));
            break;
        }
    }
}

#[cfg(test)]
mod tests;
