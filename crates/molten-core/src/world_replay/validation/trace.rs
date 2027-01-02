use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn validate_playback_transition_trail(
    trace: &PlaybackTransitionTrail,
    bounds: &PlaybackBounds,
) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(bounds.max_diagnostics);
    if trace.schema != WORLD_TRANSITION_TRACE_SCHEMA {
        issues.push(PlaybackIssue::InvalidSchema("transition-trace"));
    }
    if !super::valid_reference(&trace.trace_ref) {
        issues.push(PlaybackIssue::InvalidReference("trace-ref"));
    }
    match identify_playback_transition_trace(trace) {
        Ok(identity) if identity != trace.trace_ref => issues.push(PlaybackIssue::TraceIdentityMismatch),
        Err(issue) => issues.push(issue),
        Ok(_) => {}
    }
    issues.extend(super::validate_playback_profile(&trace.profile));
    if trace.steps.is_empty() {
        issues.push(PlaybackIssue::EmptyTrace);
    }
    if trace.steps.len() > bounds.max_steps {
        issues.push(PlaybackIssue::StepLimitExceeded);
    }
    issues.extend(validate_steps(trace, bounds));
    let sorted = super::bounded_sorted_issues(issues, bounds.max_diagnostics);
    debug_assert!(sorted.len() <= bounds.max_diagnostics);
    debug_assert!(!sorted.is_empty() || !trace.steps.is_empty());
    sorted
}

fn validate_steps(trace: &PlaybackTransitionTrail, bounds: &PlaybackBounds) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(bounds.max_diagnostics);
    let mut expected_parent = &trace.initial_commit;
    for (index, step) in trace.steps.iter().enumerate() {
        let Ok(expected_position) = u64::try_from(index) else {
            issues.push(PlaybackIssue::StepLimitExceeded);
            break;
        };
        if step.position != expected_position {
            issues.push(PlaybackIssue::NonContiguousStep {
                expected: expected_position,
                actual: step.position,
            });
        }
        if &step.expected_parent != expected_parent {
            issues.push(PlaybackIssue::StepParentMismatch {
                position: step.position,
            });
        }
        if step.profile_ref != trace.profile.profile_ref {
            issues.push(PlaybackIssue::StepProfileMismatch {
                position: step.position,
            });
        }
        if !super::valid_reference(&step.input.input_ref) {
            issues.push(PlaybackIssue::InvalidReference("transition-input-ref"));
        }
        if !super::valid_reference(&step.input.schema_ref) {
            issues.push(PlaybackIssue::InvalidReference("transition-input-schema-ref"));
        }
        if step.input.length_bytes == 0 || step.input.length_bytes > bounds.max_member_bytes {
            issues.push(PlaybackIssue::MemberByteLimitExceeded(step.input.input_ref.clone()));
        }
        expected_parent = &step.expected_successor;
    }
    debug_assert!(
        !issues.is_empty() || trace.steps.last().is_none_or(|last| expected_parent == &last.expected_successor)
    );
    debug_assert!(!issues.is_empty() || trace.steps.iter().all(|step| step.profile_ref == trace.profile.profile_ref));
    issues
}
