use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn required_playback_bundle(
    trace: &PlaybackTransitionTrail,
    commits: &[PlaybackCommitClosure],
    additional: &[PlaybackClosureRequirement],
) -> Vec<PlaybackClosureRequirement> {
    let mut requirements = alloc::collections::BTreeSet::new();
    requirements.insert(PlaybackClosureRequirement {
        object_ref: trace.trace_ref.clone(),
        role: PlaybackPodMemberRole::Trace,
    });
    requirements.insert(PlaybackClosureRequirement {
        object_ref: trace.profile.profile_ref.as_str().to_string(),
        role: PlaybackPodMemberRole::RuntimeProfile,
    });
    if let Some(cohort_ref) = &trace.profile.cohort_ref {
        requirements.insert(PlaybackClosureRequirement {
            object_ref: cohort_ref.as_str().to_string(),
            role: PlaybackPodMemberRole::RuntimeCohort,
        });
    }
    if let Some(descriptor_ref) = &trace.profile.snapshot_descriptor_ref {
        requirements.insert(PlaybackClosureRequirement {
            object_ref: descriptor_ref.clone(),
            role: PlaybackPodMemberRole::SnapshotDescriptor,
        });
    }
    for step in &trace.steps {
        requirements.insert(PlaybackClosureRequirement {
            object_ref: step.input.input_ref.clone(),
            role: PlaybackPodMemberRole::TransitionInput,
        });
    }
    requirements.extend(commits.iter().flat_map(commit_bundle_requirements));
    requirements.extend(additional.iter().cloned());
    let result: Vec<_> = requirements.into_iter().collect();
    debug_assert!(result.len() >= 2);
    debug_assert!(result.windows(2).all(|pair| pair[0] < pair[1]));
    result
}

fn commit_bundle_requirements(commit: &PlaybackCommitClosure) -> Vec<PlaybackClosureRequirement> {
    let mut entries = Vec::with_capacity(commit.roots.len().saturating_mul(2).saturating_add(1));
    entries.push(PlaybackClosureRequirement {
        object_ref: commit.commit_ref.as_str().to_string(),
        role: PlaybackPodMemberRole::WorldCommit,
    });
    entries.extend(commit.roots.iter().flat_map(root_bundle_requirements));
    entries
}

fn root_bundle_requirements(
    root: &crate::world_commit::RevisionRootRef,
) -> impl Iterator<Item = PlaybackClosureRequirement> {
    let object_ref = root.as_str().to_string();
    let semantic = semantic_root_role(root.kind()).map(|role| PlaybackClosureRequirement {
        object_ref: object_ref.clone(),
        role,
    });
    let typed = PlaybackClosureRequirement {
        object_ref,
        role: PlaybackPodMemberRole::TypedRoot(root.kind()),
    };
    core::iter::once(typed).chain(semantic)
}

/// The capsule members the observation boundary requires: the inventory, the
/// ledger, and each detached opaque diagnostic.
// r[impl molten.world_replay_boundary.observations]
pub fn required_playback_boundary_bundle(boundary: &PlaybackSightingEdge) -> Vec<PlaybackClosureRequirement> {
    let mut requirements = vec![
        PlaybackClosureRequirement {
            object_ref: boundary.inventory.inventory_ref.clone(),
            role: PlaybackPodMemberRole::SourceInventory,
        },
        PlaybackClosureRequirement {
            object_ref: boundary.ledger.ledger_ref.clone(),
            role: PlaybackPodMemberRole::ObservationLedger,
        },
    ];
    requirements.extend(boundary.opaque_diagnostics.iter().map(|diagnostic| PlaybackClosureRequirement {
        object_ref: diagnostic.descriptor_ref.clone(),
        role: PlaybackPodMemberRole::OpaqueDiagnostic,
    }));
    requirements
}

pub(crate) fn validate_commit_bundle(
    trace: &PlaybackTransitionTrail,
    commits: &[PlaybackCommitClosure],
) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(MAX_WORLD_REPLAY_DIAGNOSTICS);
    let mut by_ref = alloc::collections::BTreeMap::new();
    for commit in commits {
        let key = commit.commit_ref.as_str();
        if by_ref.insert(key, commit).is_some() {
            issues.push(duplicate_commit_issue(key));
        }
        if !commit.canonical_identity_verified {
            issues.push(unverified_commit_issue(key));
        }
        issues.extend(validate_commit_roots(commit));
    }
    issues.extend(validate_required_commits(trace, &by_ref));
    super::bounded_sorted_issues(issues, MAX_WORLD_REPLAY_DIAGNOSTICS)
}

fn duplicate_commit_issue(commit_ref: &str) -> PlaybackIssue {
    PlaybackIssue::DuplicateCommit(commit_ref.to_string())
}

fn unverified_commit_issue(commit_ref: &str) -> PlaybackIssue {
    PlaybackIssue::CommitIdentityUnverified(commit_ref.to_string())
}

pub(crate) fn validate_capsule_bundle(
    capsule: &PlaybackPod,
    requirements: &[PlaybackClosureRequirement],
    maximum: usize,
) -> Vec<PlaybackIssue> {
    let required = requirements.iter().cloned().collect::<alloc::collections::BTreeSet<_>>();
    let provided = capsule
        .members
        .iter()
        .flat_map(|member| {
            member.roles.iter().map(|role| PlaybackClosureRequirement {
                object_ref: member.object_ref.clone(),
                role: *role,
            })
        })
        .collect::<alloc::collections::BTreeSet<_>>();
    let mut issues = Vec::with_capacity(maximum);
    for missing in required.difference(&provided) {
        issues.push(PlaybackIssue::MissingClosureRole {
            object_ref: missing.object_ref.clone(),
            role: missing.role.label(),
        });
    }
    for extra in provided.difference(&required) {
        issues.push(PlaybackIssue::UndeclaredClosureRole {
            object_ref: extra.object_ref.clone(),
            role: extra.role.label(),
        });
    }
    let sorted = super::bounded_sorted_issues(issues, maximum);
    debug_assert!(sorted.len() <= maximum);
    debug_assert!(!sorted.is_empty() || required == provided);
    sorted
}

fn semantic_root_role(kind: crate::world_commit::RootKind) -> Option<PlaybackPodMemberRole> {
    match kind {
        crate::world_commit::RootKind::Artifact => Some(PlaybackPodMemberRole::Artifact),
        crate::world_commit::RootKind::Schema => Some(PlaybackPodMemberRole::Schema),
        crate::world_commit::RootKind::Policy => Some(PlaybackPodMemberRole::Policy),
        crate::world_commit::RootKind::RuntimeProfile => Some(PlaybackPodMemberRole::RuntimeProfile),
        crate::world_commit::RootKind::DurableState
        | crate::world_commit::RootKind::Tasks
        | crate::world_commit::RootKind::History
        | crate::world_commit::RootKind::Effects
        | crate::world_commit::RootKind::Scheduler
        | crate::world_commit::RootKind::Time
        | crate::world_commit::RootKind::Entropy
        | crate::world_commit::RootKind::AuthorityObservation
        | crate::world_commit::RootKind::OpaqueMachineSnapshot => None,
    }
}

fn validate_commit_roots(commit: &PlaybackCommitClosure) -> Vec<PlaybackIssue> {
    let mut root_kinds = alloc::collections::BTreeSet::new();
    commit
        .roots
        .iter()
        .filter(|root| !root_kinds.insert(root.kind()))
        .map(|root| PlaybackIssue::DuplicateCommitRoot {
            commit_ref: commit.commit_ref.as_str().to_string(),
            root_kind: root.kind(),
        })
        .collect()
}

fn validate_required_commits<'a>(
    trace: &PlaybackTransitionTrail,
    by_ref: &alloc::collections::BTreeMap<&'a str, &'a PlaybackCommitClosure>,
) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(MAX_WORLD_REPLAY_DIAGNOSTICS);
    let mut required = alloc::collections::BTreeSet::new();
    required.insert(trace.initial_commit.as_str());
    for step in &trace.steps {
        let successor_ref = step.expected_successor.as_str();
        required.insert(successor_ref);
        let Some(successor) = by_ref.get(successor_ref) else {
            issues.push(missing_commit_issue(successor_ref));
            continue;
        };
        if !successor.parents.iter().any(|parent| parent == &step.expected_parent) {
            issues.push(commit_parent_mismatch_issue(successor_ref));
        }
    }
    debug_assert!(required.contains(trace.initial_commit.as_str()));
    debug_assert!(required.len() <= trace.steps.len().saturating_add(1));
    issues.extend(
        required
            .into_iter()
            .filter(|required_ref| !by_ref.contains_key(*required_ref))
            .map(missing_commit_issue),
    );
    issues
}

fn missing_commit_issue(commit_ref: &str) -> PlaybackIssue {
    PlaybackIssue::MissingCommit(commit_ref.to_string())
}

fn commit_parent_mismatch_issue(commit_ref: &str) -> PlaybackIssue {
    PlaybackIssue::CommitParentMismatch(commit_ref.to_string())
}
