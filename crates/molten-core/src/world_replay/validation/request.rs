use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn validate_playback_plan_call(request: &PlaybackBlueprintRequest) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(request.bounds.max_diagnostics);
    issues.extend(super::validate_playback_bounds(&request.bounds));
    issues.extend(validate_playback_transition_trail(&request.trace, &request.bounds));
    issues.extend(validate_playback_pod(&request.capsule, &request.bounds));
    if request.capsule.trace_ref != request.trace.trace_ref {
        issues.push(PlaybackIssue::InvalidReference("capsule-trace-ref"));
    }
    if request.capsule.profile != request.trace.profile {
        issues.push(PlaybackIssue::UnsupportedProfile);
    }
    if request.supported_profile_refs.len() > MAX_WORLD_REPLAY_DEPENDENCY_REFS {
        issues.push(PlaybackIssue::DependencyLimitExceeded);
    }
    if !request
        .supported_profile_refs
        .iter()
        .any(|reference| reference == request.trace.profile.profile_ref.as_str())
    {
        issues.push(PlaybackIssue::UnsupportedProfile);
    }
    for reference in &request.supported_profile_refs {
        if !super::valid_reference(reference) {
            issues.push(PlaybackIssue::InvalidReference("supported-profile-ref"));
        }
    }
    issues.extend(super::validate_commit_bundle(&request.trace, &request.commits));
    if let Err(blockers) = admit_playback_observations(&request.boundary, &request.trace) {
        issues.extend(blockers.into_iter().map(PlaybackIssue::ObservationBoundary));
    }
    if issues.is_empty() {
        let mut requirements =
            required_playback_bundle(&request.trace, &request.commits, &request.additional_requirements);
        requirements.extend(required_playback_boundary_bundle(&request.boundary));
        requirements.sort();
        requirements.dedup();
        issues.extend(super::validate_capsule_bundle(&request.capsule, &requirements, request.bounds.max_diagnostics));
    }
    let sorted = super::bounded_sorted_issues(issues, request.bounds.max_diagnostics);
    debug_assert!(sorted.len() <= request.bounds.max_diagnostics);
    debug_assert!(!sorted.is_empty() || request.capsule.trace_ref == request.trace.trace_ref);
    sorted
}
