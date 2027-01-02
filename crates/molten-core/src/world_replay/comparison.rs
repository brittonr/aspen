use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.world_replay.divergence]
pub fn compare_playback(
    trace: &PlaybackTransitionTrail,
    expected_commits: &[PlaybackCommitClosure],
    observations: &[PlaybackTransitionObservation],
    bounds: &PlaybackBounds,
) -> Result<PlaybackComparison, Vec<PlaybackIssue>> {
    let expected = expected_commits
        .iter()
        .map(|commit| (commit.commit_ref.as_str(), commit))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let mut issues = validate_observations(observations, bounds);
    issues.extend(
        trace
            .steps
            .iter()
            .filter(|step| !expected.contains_key(step.expected_successor.as_str()))
            .map(|step| PlaybackIssue::MissingCommit(step.expected_successor.as_str().to_string())),
    );
    if !issues.is_empty() {
        return Err(sorted_issues(issues));
    }
    for (index, step) in trace.steps.iter().enumerate() {
        let Some(observation) = observations.get(index) else {
            return parity_with_divergence(
                index,
                make_divergence(PlaybackDivergenceKind::MissingObservation, step, None, None, Vec::new())?,
            );
        };
        if let Some(divergence) = compare_step(step, observation, &expected)? {
            return parity_with_divergence(index, divergence);
        }
    }
    if let Some(extra) = observations.get(trace.steps.len()) {
        let last = trace.steps.last().ok_or_else(|| vec![PlaybackIssue::EmptyTrace])?;
        return parity_with_divergence(
            trace.steps.len(),
            make_divergence(PlaybackDivergenceKind::UnexpectedObservation, last, Some(extra), None, Vec::new())?,
        );
    }
    debug_assert_eq!(observations.len(), trace.steps.len());
    debug_assert!(issues.is_empty());
    Ok(PlaybackComparison {
        complete: true,
        matched_steps: trace.steps.len(),
        divergence: None,
    })
}

fn compare_step(
    step: &PlaybackTransitionStep,
    observation: &PlaybackTransitionObservation,
    expected: &alloc::collections::BTreeMap<&str, &PlaybackCommitClosure>,
) -> Result<Option<PlaybackDivergence>, Vec<PlaybackIssue>> {
    if observation.position != step.position {
        return Err(vec![PlaybackIssue::ObservationPositionMismatch {
            expected: step.position,
            actual: observation.position,
        }]);
    }
    if observation.observed_parent != step.expected_parent {
        return make_divergence(PlaybackDivergenceKind::ParentMismatch, step, Some(observation), None, Vec::new())
            .map(Some);
    }
    debug_assert_eq!(observation.position, step.position);
    debug_assert_eq!(observation.observed_parent, step.expected_parent);
    let Some(expected_commit) = expected.get(step.expected_successor.as_str()) else {
        return Err(vec![PlaybackIssue::MissingCommit(
            step.expected_successor.as_str().to_string(),
        )]);
    };
    let root_kind = first_root_difference(&expected_commit.roots, &observation.actual.roots);
    if observation.actual.commit_ref != step.expected_successor {
        let field_path = first_field_path(root_kind, &observation.field_differences);
        return make_divergence(
            if root_kind.is_some() {
                PlaybackDivergenceKind::RootMismatch
            } else {
                PlaybackDivergenceKind::CommitMismatch
            },
            step,
            Some(observation),
            root_kind,
            field_path,
        )
        .map(Some);
    }
    // r[impl molten.world_commit.replay_sealed_observation_and_full_comparison]
    // A matching commit ref is not enough: the observed roots and every
    // reported field difference are compared too, so a capture whose roots or
    // fields diverge under an equal commit ref is still a divergence.
    let divergent_root = match root_kind {
        Some(kind) => Some((kind, first_field_path(Some(kind), &observation.field_differences))),
        None => first_field_difference(&observation.field_differences),
    };
    match divergent_root {
        None => Ok(None),
        Some((kind, field_path)) => {
            make_divergence(PlaybackDivergenceKind::RootMismatch, step, Some(observation), Some(kind), field_path)
                .map(Some)
        }
    }
}

fn first_field_difference(
    differences: &[PlaybackFieldDifference],
) -> Option<(crate::world_commit::RootKind, Vec<String>)> {
    differences.iter().map(|difference| (difference.root_kind, difference.field_path.clone())).min()
}

fn parity_with_divergence(
    matched_steps: usize,
    divergence: PlaybackDivergence,
) -> Result<PlaybackComparison, Vec<PlaybackIssue>> {
    Ok(PlaybackComparison {
        complete: false,
        matched_steps,
        divergence: Some(divergence),
    })
}

fn validate_observations(
    observations: &[PlaybackTransitionObservation],
    bounds: &PlaybackBounds,
) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(bounds.max_diagnostics);
    if observations.len() > bounds.max_steps {
        issues.push(PlaybackIssue::ObservationLimitExceeded);
    }
    for observation in observations {
        issues.extend(validate_observed_roots(observation));
        for difference in &observation.field_differences {
            if difference.field_path.is_empty() || difference.field_path.len() > bounds.max_field_path_segments {
                issues.push(PlaybackIssue::FieldPathLimitExceeded);
            }
            if difference
                .field_path
                .iter()
                .any(|segment| !valid_field_segment(segment, bounds.max_field_segment_bytes))
            {
                issues.push(PlaybackIssue::InvalidFieldPath);
            }
        }
    }
    let sorted = bounded_sorted_issues(issues, bounds.max_diagnostics);
    debug_assert!(sorted.len() <= bounds.max_diagnostics);
    debug_assert!(!sorted.is_empty() || observations.len() <= bounds.max_steps);
    sorted
}

fn validate_observed_roots(observation: &PlaybackTransitionObservation) -> Vec<PlaybackIssue> {
    let mut root_kinds = alloc::collections::BTreeSet::new();
    observation
        .actual
        .roots
        .iter()
        .filter(|root| !root_kinds.insert(root.kind()))
        .map(|root| PlaybackIssue::DuplicateCommitRoot {
            commit_ref: observation.actual.commit_ref.as_str().to_string(),
            root_kind: root.kind(),
        })
        .collect()
}

fn first_root_difference(
    expected: &[crate::world_commit::RevisionRootRef],
    actual: &[crate::world_commit::RevisionRootRef],
) -> Option<crate::world_commit::RootKind> {
    let expected = expected
        .iter()
        .map(|root| (root.kind(), root.as_str()))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let actual = actual
        .iter()
        .map(|root| (root.kind(), root.as_str()))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let kinds = expected.keys().chain(actual.keys()).copied().collect::<alloc::collections::BTreeSet<_>>();
    kinds.into_iter().find(|kind| expected.get(kind) != actual.get(kind))
}

fn first_field_path(
    root_kind: Option<crate::world_commit::RootKind>,
    differences: &[PlaybackFieldDifference],
) -> Vec<String> {
    let Some(root_kind) = root_kind else {
        return Vec::new();
    };
    let mut paths = differences
        .iter()
        .filter(|difference| difference.root_kind == root_kind)
        .map(|difference| difference.field_path.clone())
        .collect::<Vec<_>>();
    paths.sort();
    paths.into_iter().next().unwrap_or_default()
}

fn make_divergence(
    kind: PlaybackDivergenceKind,
    step: &PlaybackTransitionStep,
    observation: Option<&PlaybackTransitionObservation>,
    root_kind: Option<crate::world_commit::RootKind>,
    field_path: Vec<String>,
) -> Result<PlaybackDivergence, Vec<PlaybackIssue>> {
    let mut divergence = PlaybackDivergence {
        schema: WORLD_REPLAY_DIVERGENCE_SCHEMA.to_string(),
        divergence_ref: placeholder_ref(),
        kind,
        position: step.position,
        expected_parent: step.expected_parent.clone(),
        observed_parent: observation.map(|value| value.observed_parent.clone()),
        expected_commit: step.expected_successor.clone(),
        actual_commit: observation.map(|value| value.actual.commit_ref.clone()),
        root_kind,
        field_path,
    };
    divergence.divergence_ref = identify_playback_divergence(&divergence).map_err(|issue| vec![issue])?;
    Ok(divergence)
}

fn placeholder_ref() -> String {
    const ZERO_DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";
    format!("blake3:{ZERO_DIGEST}")
}
