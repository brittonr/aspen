use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn required_world_replay_closure(
    trace: &WorldTransitionTrace,
    commits: &[WorldReplayCommitClosure],
    additional: &[WorldReplayClosureRequirement],
) -> Vec<WorldReplayClosureRequirement> {
    let mut requirements = alloc::collections::BTreeSet::new();
    requirements.insert(WorldReplayClosureRequirement {
        object_ref: trace.trace_ref.clone(),
        role: WorldReplayCapsuleMemberRole::Trace,
    });
    requirements.insert(WorldReplayClosureRequirement {
        object_ref: trace.profile.profile_ref.as_str().to_string(),
        role: WorldReplayCapsuleMemberRole::RuntimeProfile,
    });
    if let Some(cohort_ref) = &trace.profile.cohort_ref {
        requirements.insert(WorldReplayClosureRequirement {
            object_ref: cohort_ref.as_str().to_string(),
            role: WorldReplayCapsuleMemberRole::RuntimeCohort,
        });
    }
    if let Some(descriptor_ref) = &trace.profile.snapshot_descriptor_ref {
        requirements.insert(WorldReplayClosureRequirement {
            object_ref: descriptor_ref.clone(),
            role: WorldReplayCapsuleMemberRole::SnapshotDescriptor,
        });
    }
    for step in &trace.steps {
        requirements.insert(WorldReplayClosureRequirement {
            object_ref: step.input.input_ref.clone(),
            role: WorldReplayCapsuleMemberRole::TransitionInput,
        });
    }
    requirements.extend(commits.iter().flat_map(commit_closure_requirements));
    requirements.extend(additional.iter().cloned());
    requirements.into_iter().collect()
}

fn commit_closure_requirements(commit: &WorldReplayCommitClosure) -> Vec<WorldReplayClosureRequirement> {
    let mut entries = Vec::with_capacity(commit.roots.len().saturating_mul(2).saturating_add(1));
    entries.push(WorldReplayClosureRequirement {
        object_ref: commit.commit_ref.as_str().to_string(),
        role: WorldReplayCapsuleMemberRole::WorldCommit,
    });
    entries.extend(commit.roots.iter().flat_map(root_closure_requirements));
    entries
}

fn root_closure_requirements(
    root: &crate::world_commit::WorldRootRef,
) -> impl Iterator<Item = WorldReplayClosureRequirement> {
    let object_ref = root.as_str().to_string();
    let semantic = semantic_root_role(root.kind()).map(|role| WorldReplayClosureRequirement {
        object_ref: object_ref.clone(),
        role,
    });
    let typed = WorldReplayClosureRequirement {
        object_ref,
        role: WorldReplayCapsuleMemberRole::TypedRoot(root.kind()),
    };
    core::iter::once(typed).chain(semantic)
}

/// The capsule members the observation boundary requires: the inventory, the
/// ledger, and each detached opaque diagnostic.
// r[impl molten.world_replay_boundary.observations]
pub fn required_world_replay_boundary_closure(
    boundary: &WorldReplayObservationBoundary,
) -> Vec<WorldReplayClosureRequirement> {
    let mut requirements = vec![
        WorldReplayClosureRequirement {
            object_ref: boundary.inventory.inventory_ref.clone(),
            role: WorldReplayCapsuleMemberRole::SourceInventory,
        },
        WorldReplayClosureRequirement {
            object_ref: boundary.ledger.ledger_ref.clone(),
            role: WorldReplayCapsuleMemberRole::ObservationLedger,
        },
    ];
    requirements.extend(boundary.opaque_diagnostics.iter().map(|diagnostic| WorldReplayClosureRequirement {
        object_ref: diagnostic.descriptor_ref.clone(),
        role: WorldReplayCapsuleMemberRole::OpaqueDiagnostic,
    }));
    requirements
}

pub(crate) fn validate_commit_closure(
    trace: &WorldTransitionTrace,
    commits: &[WorldReplayCommitClosure],
) -> Vec<WorldReplayIssue> {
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

fn duplicate_commit_issue(commit_ref: &str) -> WorldReplayIssue {
    WorldReplayIssue::DuplicateCommit(commit_ref.to_string())
}

fn unverified_commit_issue(commit_ref: &str) -> WorldReplayIssue {
    WorldReplayIssue::CommitIdentityUnverified(commit_ref.to_string())
}

pub(crate) fn validate_capsule_closure(
    capsule: &WorldReplayCapsule,
    requirements: &[WorldReplayClosureRequirement],
    maximum: usize,
) -> Vec<WorldReplayIssue> {
    let required = requirements.iter().cloned().collect::<alloc::collections::BTreeSet<_>>();
    let provided = capsule
        .members
        .iter()
        .flat_map(|member| {
            member.roles.iter().map(|role| WorldReplayClosureRequirement {
                object_ref: member.object_ref.clone(),
                role: *role,
            })
        })
        .collect::<alloc::collections::BTreeSet<_>>();
    let mut issues = Vec::with_capacity(maximum);
    for missing in required.difference(&provided) {
        issues.push(WorldReplayIssue::MissingClosureRole {
            object_ref: missing.object_ref.clone(),
            role: missing.role.label(),
        });
    }
    for extra in provided.difference(&required) {
        issues.push(WorldReplayIssue::UndeclaredClosureRole {
            object_ref: extra.object_ref.clone(),
            role: extra.role.label(),
        });
    }
    super::bounded_sorted_issues(issues, maximum)
}

fn semantic_root_role(kind: crate::world_commit::RootKind) -> Option<WorldReplayCapsuleMemberRole> {
    match kind {
        crate::world_commit::RootKind::Artifact => Some(WorldReplayCapsuleMemberRole::Artifact),
        crate::world_commit::RootKind::Schema => Some(WorldReplayCapsuleMemberRole::Schema),
        crate::world_commit::RootKind::Policy => Some(WorldReplayCapsuleMemberRole::Policy),
        crate::world_commit::RootKind::RuntimeProfile => Some(WorldReplayCapsuleMemberRole::RuntimeProfile),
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

fn validate_commit_roots(commit: &WorldReplayCommitClosure) -> Vec<WorldReplayIssue> {
    let mut root_kinds = alloc::collections::BTreeSet::new();
    commit
        .roots
        .iter()
        .filter(|root| !root_kinds.insert(root.kind()))
        .map(|root| WorldReplayIssue::DuplicateCommitRoot {
            commit_ref: commit.commit_ref.as_str().to_string(),
            root_kind: root.kind(),
        })
        .collect()
}

fn validate_required_commits<'a>(
    trace: &WorldTransitionTrace,
    by_ref: &alloc::collections::BTreeMap<&'a str, &'a WorldReplayCommitClosure>,
) -> Vec<WorldReplayIssue> {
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
    issues.extend(
        required
            .into_iter()
            .filter(|required_ref| !by_ref.contains_key(*required_ref))
            .map(missing_commit_issue),
    );
    issues
}

fn missing_commit_issue(commit_ref: &str) -> WorldReplayIssue {
    WorldReplayIssue::MissingCommit(commit_ref.to_string())
}

fn commit_parent_mismatch_issue(commit_ref: &str) -> WorldReplayIssue {
    WorldReplayIssue::CommitParentMismatch(commit_ref.to_string())
}
