#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const TERMINAL_RESTORE_STEP_COUNT: usize = 2;

mod graph;

// r[impl molten.world_commit.restore]
pub fn validate_closure(request: &super::ClosureRequest) -> super::ClosureReport {
    let mut issues = validate_closure_bound(request);
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return super::ClosureReport {
            commit_ref: request.commit_ref.clone(),
            complete: false,
            first_missing_root: None,
            issues,
        };
    }
    let core = match super::validate_and_normalize_base(&request.core, &request.bounds) {
        Ok(core) => core,
        Err(core_issues) => {
            // r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
            issues.extend(core_issues.into_iter().map(super::ClosureError::InvalidCore));
            request.core.clone()
        }
    };
    let (first_missing_root, root_issues) = validate_root_objects(request, &core);
    issues.extend(root_issues);
    issues.extend(validate_parent_graph(request, &core));
    issues.sort();
    issues.dedup();
    debug_assert!(issues.windows(2).all(|pair| pair[0] < pair[1]));
    debug_assert!(first_missing_root.is_none() || !issues.is_empty());
    super::ClosureReport {
        commit_ref: request.commit_ref.clone(),
        complete: issues.is_empty(),
        first_missing_root,
        issues,
    }
}

// r[impl molten.world_commit.restore]
pub fn plan_recover(
    commit_ref: &super::WorldCommitRef,
    core: &super::RevisionBase,
    closure: &super::ClosureReport,
) -> Result<super::RestorePlan, super::RestoreIssue> {
    if closure.commit_ref != *commit_ref {
        return Err(super::RestoreIssue::ClosureCommitMismatch);
    }
    if !closure.complete {
        return Err(super::RestoreIssue::IncompleteClosure(closure.issues.clone()));
    }
    let core = super::validate_and_normalize_base(core, &super::protocol_bounds())
        .map_err(|_| super::RestoreIssue::InvalidCore)?;
    let mut steps = Vec::with_capacity(core.roots.len().saturating_add(TERMINAL_RESTORE_STEP_COUNT));
    for (kind, step) in [
        (super::RootKind::Schema, super::RestoreStepKind::VerifySchema),
        (super::RootKind::Artifact, super::RestoreStepKind::MaterializeArtifacts),
        (super::RootKind::Policy, super::RestoreStepKind::AdmitPolicy),
        (super::RootKind::RuntimeProfile, super::RestoreStepKind::AdmitRuntimeProfile),
    ] {
        steps.push(build_root_step(&core, kind, step)?);
    }
    for (kind, step) in [
        (super::RootKind::DurableState, super::RestoreStepKind::RestoreDurableState),
        (super::RootKind::History, super::RestoreStepKind::RestoreHistory),
        (super::RootKind::Tasks, super::RestoreStepKind::RestoreTasks),
        (super::RootKind::Scheduler, super::RestoreStepKind::RestoreScheduler),
        (super::RootKind::Time, super::RestoreStepKind::RestoreTime),
        (super::RootKind::Entropy, super::RestoreStepKind::RestoreEntropy),
        (super::RootKind::Effects, super::RestoreStepKind::RestoreEffects),
        (super::RootKind::AuthorityObservation, super::RestoreStepKind::RecordAuthorityObservation),
        (super::RootKind::OpaqueMachineSnapshot, super::RestoreStepKind::RestoreOpaqueMachineSnapshot),
    ] {
        if let Some(built) = build_optional_root_step(&core, kind, step) {
            steps.push(built);
        }
    }
    steps.push(super::RestoreStep {
        kind: super::RestoreStepKind::RecheckCurrentAdmission,
        root: None,
    });
    steps.push(super::RestoreStep {
        kind: super::RestoreStepKind::ActivateRuntime,
        root: None,
    });
    let replay: Vec<_> = core
        .roots
        .iter()
        .map(|root| super::RootReplayClassification {
            root_kind: root.kind(),
            class: super::replay_class(root.kind()),
        })
        .collect();
    debug_assert_eq!(steps.last().map(|step| step.kind), Some(super::RestoreStepKind::ActivateRuntime));
    debug_assert_eq!(replay.len(), core.roots.len());
    Ok(super::RestorePlan {
        commit_ref: commit_ref.clone(),
        steps,
        replay,
        current_admission_required: true,
    })
}

fn validate_closure_bound(request: &super::ClosureRequest) -> Vec<super::ClosureError> {
    let bound_issues = super::validate_bounds(&request.bounds);
    if !bound_issues.is_empty() {
        return bound_issues.into_iter().map(super::ClosureError::InvalidCore).collect();
    }
    let direct_objects = request.roots.len().saturating_add(request.parent_graph.len());
    if direct_objects > request.bounds.max_closure_objects {
        return vec![super::ClosureError::BoundExceeded {
            field: "closure-objects",
            actual: direct_objects,
            maximum: request.bounds.max_closure_objects,
        }];
    }
    let actual_parent_max = request
        .parent_graph
        .iter()
        .map(|observation| observation.parents.len())
        .chain(core::iter::once(request.core.parents.len()))
        .max()
        .unwrap_or(0);
    if actual_parent_max > request.bounds.max_parents {
        return vec![super::ClosureError::BoundExceeded {
            field: "parent-edges-per-commit",
            actual: actual_parent_max,
            maximum: request.bounds.max_parents,
        }];
    }
    let parent_edges = request
        .parent_graph
        .iter()
        .map(|observation| observation.parents.len())
        .fold(request.core.parents.len(), usize::saturating_add);
    let observed = direct_objects.saturating_add(parent_edges);
    if observed > request.bounds.max_closure_objects {
        return vec![super::ClosureError::BoundExceeded {
            field: "closure-objects-and-edges",
            actual: observed,
            maximum: request.bounds.max_closure_objects,
        }];
    }
    debug_assert!(actual_parent_max <= request.bounds.max_parents);
    debug_assert!(observed <= request.bounds.max_closure_objects);
    Vec::new()
}

fn validate_root_objects(
    request: &super::ClosureRequest,
    core: &super::RevisionBase,
) -> (Option<super::RootKind>, Vec<super::ClosureError>) {
    let mut issues = Vec::with_capacity(request.roots.len().saturating_add(core.roots.len()));
    let mut observations = alloc::collections::BTreeMap::new();
    for observation in &request.roots {
        let kind = observation.root.kind();
        if observations.insert(kind, observation).is_some() {
            issues.push(super::ClosureError::DuplicateRootObservation(kind));
        }
        if super::root_for_kind(&core.roots, kind).is_none() {
            issues.push(super::ClosureError::UnexpectedRootObservation(kind));
        }
    }
    let mut first_missing = None;
    for root in &core.roots {
        let kind = root.kind();
        let Some(observation) = observations.get(&kind) else {
            issues.push(super::ClosureError::MissingRootObject(kind));
            first_missing.get_or_insert(kind);
            continue;
        };
        if !observation.object_present {
            issues.push(super::ClosureError::MissingRootObject(kind));
            first_missing.get_or_insert(kind);
        }
        if observation.root != *root || !observation.identity_matches {
            issues.push(super::ClosureError::RootIdentityMismatch(kind));
        }
        if !observation.schema_matches {
            issues.push(super::ClosureError::RootSchemaMismatch(kind));
        }
    }
    debug_assert!(observations.len() <= request.roots.len());
    debug_assert!(first_missing.is_none() || !issues.is_empty());
    (first_missing, issues)
}

fn validate_parent_graph(request: &super::ClosureRequest, core: &super::RevisionBase) -> Vec<super::ClosureError> {
    let mut issues = Vec::with_capacity(request.parent_graph.len().saturating_add(core.parents.len()));
    let mut graph = alloc::collections::BTreeMap::<super::WorldCommitRef, Vec<super::WorldCommitRef>>::new();
    graph.insert(request.commit_ref.clone(), core.parents.clone());
    for observation in &request.parent_graph {
        super::validate_parent_edges(&observation.commit_ref, &observation.parents, &request.bounds, &mut issues);
        if graph.insert(observation.commit_ref.clone(), observation.parents.clone()).is_some() {
            issues.push(duplicate_parent_observation_issue(&observation.commit_ref));
        }
        if !observation.object_present {
            issues.push(missing_parent_object_issue(&observation.commit_ref));
        }
    }
    super::validate_parent_edges(&request.commit_ref, &core.parents, &request.bounds, &mut issues);
    for (commit_ref, parents) in &graph {
        for parent in parents {
            if !graph.contains_key(parent) {
                issues.push(super::ClosureError::MissingParentObservation(format!(
                    "{} -> {}",
                    commit_ref.as_str(),
                    parent.as_str()
                )));
            }
        }
    }
    // Every supplied observation must belong to the subject's ancestry, and cycle detection
    // starts from every node so a detached `X -> Y -> X` component cannot hide from the walk.
    issues.extend(
        graph::unreachable_observations(&request.commit_ref, &graph)
            .into_iter()
            .map(|unreachable| super::ClosureError::UnreachableParentObservation(unreachable.as_str().to_string())),
    );
    if let Some(cycle) = graph::first_cycle(&request.commit_ref, &graph) {
        issues.push(super::ClosureError::ParentCycle(cycle.as_str().to_string()));
    }
    debug_assert!(graph.contains_key(&request.commit_ref));
    debug_assert!(graph.len() <= request.parent_graph.len().saturating_add(1));
    issues
}

fn duplicate_parent_observation_issue(commit_ref: &super::WorldCommitRef) -> super::ClosureError {
    super::ClosureError::DuplicateParentObservation(commit_ref.as_str().to_string())
}

fn missing_parent_object_issue(commit_ref: &super::WorldCommitRef) -> super::ClosureError {
    super::ClosureError::MissingParentObject(commit_ref.as_str().to_string())
}

fn build_root_step(
    core: &super::RevisionBase,
    kind: super::RootKind,
    step: super::RestoreStepKind,
) -> Result<super::RestoreStep, super::RestoreIssue> {
    let root = super::root_for_kind(&core.roots, kind).cloned().ok_or(super::RestoreIssue::RootUnavailable(kind))?;
    Ok(super::RestoreStep {
        kind: step,
        root: Some(root),
    })
}

fn build_optional_root_step(
    core: &super::RevisionBase,
    kind: super::RootKind,
    step: super::RestoreStepKind,
) -> Option<super::RestoreStep> {
    super::root_for_kind(&core.roots, kind).map(|root| super::RestoreStep {
        kind: step,
        root: Some(root.clone()),
    })
}
