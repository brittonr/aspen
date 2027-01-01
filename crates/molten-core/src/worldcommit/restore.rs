use alloc::collections::BTreeMap;

use super::ClosureIssue;
use super::ClosureReport;
use super::ClosureRequest;
use super::RestoreIssue;
use super::RestorePlan;
use super::RestoreStep;
use super::RestoreStepKind;
use super::RootKind;
use super::RootReplayClassification;
use super::WorldCommitCore;
use super::WorldCommitRef;
use super::root_for_kind;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const TERMINAL_RESTORE_STEP_COUNT: usize = 2;

mod graph;

// r[impl molten.world_commit.restore]
pub fn validate_closure(request: &ClosureRequest) -> ClosureReport {
    let mut issues = validate_closure_bound(request);
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return ClosureReport {
            commit_ref: request.commit_ref.clone(),
            complete: false,
            first_missing_root: None,
            issues,
        };
    }
    let core = match super::validate_and_normalize_core(&request.core, &request.bounds) {
        Ok(core) => core,
        Err(core_issues) => {
            // r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
            issues.extend(core_issues.into_iter().map(ClosureIssue::InvalidCore));
            request.core.clone()
        }
    };
    let (first_missing_root, root_issues) = validate_root_objects(request, &core);
    issues.extend(root_issues);
    issues.extend(validate_parent_graph(request, &core));
    issues.sort();
    issues.dedup();
    ClosureReport {
        commit_ref: request.commit_ref.clone(),
        complete: issues.is_empty(),
        first_missing_root,
        issues,
    }
}

// r[impl molten.world_commit.restore]
pub fn plan_restore(
    commit_ref: &WorldCommitRef,
    core: &WorldCommitCore,
    closure: &ClosureReport,
) -> Result<RestorePlan, RestoreIssue> {
    if closure.commit_ref != *commit_ref {
        return Err(RestoreIssue::ClosureCommitMismatch);
    }
    if !closure.complete {
        return Err(RestoreIssue::IncompleteClosure(closure.issues.clone()));
    }
    let core =
        super::validate_and_normalize_core(core, &super::protocol_bounds()).map_err(|_| RestoreIssue::InvalidCore)?;
    let mut steps = Vec::with_capacity(core.roots.len().saturating_add(TERMINAL_RESTORE_STEP_COUNT));
    for (kind, step) in [
        (RootKind::Schema, RestoreStepKind::VerifySchema),
        (RootKind::Artifact, RestoreStepKind::MaterializeArtifacts),
        (RootKind::Policy, RestoreStepKind::AdmitPolicy),
        (RootKind::RuntimeProfile, RestoreStepKind::AdmitRuntimeProfile),
    ] {
        steps.push(build_root_step(&core, kind, step)?);
    }
    for (kind, step) in [
        (RootKind::DurableState, RestoreStepKind::RestoreDurableState),
        (RootKind::History, RestoreStepKind::RestoreHistory),
        (RootKind::Tasks, RestoreStepKind::RestoreTasks),
        (RootKind::Scheduler, RestoreStepKind::RestoreScheduler),
        (RootKind::Time, RestoreStepKind::RestoreTime),
        (RootKind::Entropy, RestoreStepKind::RestoreEntropy),
        (RootKind::Effects, RestoreStepKind::RestoreEffects),
        (RootKind::AuthorityObservation, RestoreStepKind::RecordAuthorityObservation),
        (RootKind::OpaqueMachineSnapshot, RestoreStepKind::RestoreOpaqueMachineSnapshot),
    ] {
        if let Some(built) = build_optional_root_step(&core, kind, step) {
            steps.push(built);
        }
    }
    steps.push(RestoreStep {
        kind: RestoreStepKind::RecheckCurrentAdmission,
        root: None,
    });
    steps.push(RestoreStep {
        kind: RestoreStepKind::ActivateRuntime,
        root: None,
    });
    let replay = core
        .roots
        .iter()
        .map(|root| RootReplayClassification {
            root_kind: root.kind(),
            class: super::replay_class(root.kind()),
        })
        .collect();
    Ok(RestorePlan {
        commit_ref: commit_ref.clone(),
        steps,
        replay,
        current_admission_required: true,
    })
}

fn validate_closure_bound(request: &ClosureRequest) -> Vec<ClosureIssue> {
    let bound_issues = super::validate_bounds(&request.bounds);
    if !bound_issues.is_empty() {
        return bound_issues.into_iter().map(ClosureIssue::InvalidCore).collect();
    }
    let direct_objects = request.roots.len().saturating_add(request.parent_graph.len());
    if direct_objects > request.bounds.max_closure_objects {
        return vec![ClosureIssue::BoundExceeded {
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
        return vec![ClosureIssue::BoundExceeded {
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
        return vec![ClosureIssue::BoundExceeded {
            field: "closure-objects-and-edges",
            actual: observed,
            maximum: request.bounds.max_closure_objects,
        }];
    }
    Vec::new()
}

fn validate_root_objects(request: &ClosureRequest, core: &WorldCommitCore) -> (Option<RootKind>, Vec<ClosureIssue>) {
    let mut issues = Vec::with_capacity(request.roots.len().saturating_add(core.roots.len()));
    let mut observations = BTreeMap::new();
    for observation in &request.roots {
        let kind = observation.root.kind();
        if observations.insert(kind, observation).is_some() {
            issues.push(ClosureIssue::DuplicateRootObservation(kind));
        }
        if root_for_kind(&core.roots, kind).is_none() {
            issues.push(ClosureIssue::UnexpectedRootObservation(kind));
        }
    }
    let mut first_missing = None;
    for root in &core.roots {
        let kind = root.kind();
        let Some(observation) = observations.get(&kind) else {
            issues.push(ClosureIssue::MissingRootObject(kind));
            first_missing.get_or_insert(kind);
            continue;
        };
        if !observation.object_present {
            issues.push(ClosureIssue::MissingRootObject(kind));
            first_missing.get_or_insert(kind);
        }
        if observation.root != *root || !observation.identity_matches {
            issues.push(ClosureIssue::RootIdentityMismatch(kind));
        }
        if !observation.schema_matches {
            issues.push(ClosureIssue::RootSchemaMismatch(kind));
        }
    }
    (first_missing, issues)
}

fn validate_parent_graph(request: &ClosureRequest, core: &WorldCommitCore) -> Vec<ClosureIssue> {
    let mut issues = Vec::with_capacity(request.parent_graph.len().saturating_add(core.parents.len()));
    let mut graph = BTreeMap::<WorldCommitRef, Vec<WorldCommitRef>>::new();
    graph.insert(request.commit_ref.clone(), core.parents.clone());
    for observation in &request.parent_graph {
        super::validate_parent_edges(&observation.commit_ref, &observation.parents, &request.bounds, &mut issues);
        if graph.insert(observation.commit_ref.clone(), observation.parents.clone()).is_some() {
            issues.push(ClosureIssue::DuplicateParentObservation(observation.commit_ref.as_str().to_string()));
        }
        if !observation.object_present {
            issues.push(ClosureIssue::MissingParentObject(observation.commit_ref.as_str().to_string()));
        }
    }
    super::validate_parent_edges(&request.commit_ref, &core.parents, &request.bounds, &mut issues);
    for (commit_ref, parents) in &graph {
        for parent in parents {
            if !graph.contains_key(parent) {
                issues.push(ClosureIssue::MissingParentObservation(format!(
                    "{} -> {}",
                    commit_ref.as_str(),
                    parent.as_str()
                )));
            }
        }
    }
    // Every supplied observation must belong to the subject's ancestry, and cycle detection
    // starts from every node so a detached `X -> Y -> X` component cannot hide from the walk.
    for unreachable in graph::unreachable_observations(&request.commit_ref, &graph) {
        issues.push(ClosureIssue::UnreachableParentObservation(unreachable.as_str().to_string()));
    }
    if let Some(cycle) = graph::first_cycle(&request.commit_ref, &graph) {
        issues.push(ClosureIssue::ParentCycle(cycle.as_str().to_string()));
    }
    issues
}

fn build_root_step(core: &WorldCommitCore, kind: RootKind, step: RestoreStepKind) -> Result<RestoreStep, RestoreIssue> {
    let root = root_for_kind(&core.roots, kind).cloned().ok_or(RestoreIssue::RootUnavailable(kind))?;
    Ok(RestoreStep {
        kind: step,
        root: Some(root),
    })
}

fn build_optional_root_step(core: &WorldCommitCore, kind: RootKind, step: RestoreStepKind) -> Option<RestoreStep> {
    root_for_kind(&core.roots, kind).map(|root| RestoreStep {
        kind: step,
        root: Some(root.clone()),
    })
}
