#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod issue;

pub use issue::RecordError;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RevisionFence {
    pub root_kind: super::RootKind,
    pub source_id: String,
    pub observed_revision: u64,
}

impl RevisionFence {
    pub fn new(
        root_kind: super::RootKind,
        source_id: impl Into<String>,
        observed_revision: u64,
    ) -> Result<Self, super::RevisionPointerError> {
        let source_id = source_id.into();
        super::validate_source_id(&source_id)?;
        Ok(Self {
            root_kind,
            source_id,
            observed_revision,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservationStability {
    Immutable,
    Mutable(RevisionFence),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootObservation {
    pub root: super::RevisionRootRef,
    pub source_kind: super::RootKind,
    pub schema_validated: bool,
    pub stability: ObservationStability,
    pub durable: bool,
    pub inventory_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordRequest {
    pub version: super::RevisionVersion,
    pub profile: super::SnapshotProfile,
    pub parents: Vec<super::WorldCommitRef>,
    pub observations: Vec<RootObservation>,
    pub bounds: super::RevisionBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordPlan {
    pub core: super::RevisionBase,
    pub roots_to_persist: Vec<super::RevisionRootRef>,
    pub revision_fences: Vec<RevisionFence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionRecheck {
    pub root_kind: super::RootKind,
    pub source_id: String,
    pub current_revision: u64,
    pub inventory_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionComparison {
    pub current: bool,
    pub issues: Vec<RecordError>,
}

// r[impl molten.world_commit.capture]
pub fn plan_record(request: &RecordRequest) -> Result<RecordPlan, Vec<RecordError>> {
    let mut issues = super::validate_bounds(&request.bounds);
    issues.extend(validate_observation_bound(request));
    if request.parents.len() > request.bounds.max_parents {
        issues.push(RecordError::BoundExceeded {
            field: "parents",
            actual: request.parents.len(),
            maximum: request.bounds.max_parents,
        });
    }
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return Err(issues);
    }
    let (roots, mut roots_to_persist, mut revision_fences) = collect_observations(request, &mut issues);
    if revision_fences.len() > request.bounds.max_revision_fences {
        issues.push(RecordError::BoundExceeded {
            field: "revision-fences",
            actual: revision_fences.len(),
            maximum: request.bounds.max_revision_fences,
        });
    }
    let candidate = super::RevisionBase {
        version: request.version,
        profile: request.profile.clone(),
        parents: request.parents.clone(),
        roots,
        completeness: super::CompletenessClaim::for_profile(request.profile.kind),
    };
    let normalized = match super::validate_and_normalize_base(&candidate, &request.bounds) {
        Ok(normalized) => Some(normalized),
        Err(core_issues) => {
            issues.extend(core_issues);
            None
        }
    };
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return Err(issues);
    }
    roots_to_persist
        .sort_by(|left, right| left.kind().cmp(&right.kind()).then_with(|| left.as_str().cmp(right.as_str())));
    revision_fences.sort();
    let Some(core) = normalized else {
        return Err(vec![RecordError::CompletenessMismatch]);
    };
    debug_assert!(roots_to_persist.len() <= request.observations.len());
    debug_assert!(revision_fences.len() <= request.bounds.max_revision_fences);
    Ok(RecordPlan {
        core,
        roots_to_persist,
        revision_fences,
    })
}

fn collect_observations(
    request: &RecordRequest,
    issues: &mut Vec<RecordError>,
) -> (Vec<super::RevisionRootRef>, Vec<super::RevisionRootRef>, Vec<RevisionFence>) {
    let mut roots = Vec::with_capacity(request.observations.len());
    let mut roots_to_persist = Vec::with_capacity(request.observations.len());
    let mut revision_fences = Vec::with_capacity(request.bounds.max_revision_fences);
    let mut fence_sources = alloc::collections::BTreeSet::new();
    for observation in &request.observations {
        issues.extend(validate_observation(observation));
        roots.push(observation.root.clone());
        if !observation.durable {
            roots_to_persist.push(observation.root.clone());
        }
        if let ObservationStability::Mutable(fence) = &observation.stability {
            if !fence_sources.insert(fence.source_id.as_str()) {
                issues.push(RecordError::DuplicateFenceSource(fence.source_id.clone()));
            }
            revision_fences.push(fence.clone());
        }
    }
    debug_assert_eq!(roots.len(), request.observations.len());
    debug_assert!(roots_to_persist.len() <= roots.len());
    (roots, roots_to_persist, revision_fences)
}

// r[impl molten.world_commit.capture]
pub fn compare_revision_rechecks(plan: &RecordPlan, rechecks: &[RevisionRecheck]) -> RevisionComparison {
    let max_issues = plan.revision_fences.len().saturating_add(rechecks.len());
    let mut issues = Vec::with_capacity(max_issues);
    let expected = plan
        .revision_fences
        .iter()
        .map(|fence| (fence.source_id.as_str(), fence))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let expected_count = expected.len();
    let mut actual = alloc::collections::BTreeMap::new();
    for recheck in rechecks {
        if actual.insert(recheck.source_id.as_str(), recheck).is_some() {
            issues.push(RecordError::DuplicateRecheck(recheck.source_id.clone()));
        }
    }
    for (source_id, fence) in expected {
        let Some(recheck) = actual.remove(source_id) else {
            issues.push(RecordError::MissingRecheck(fence.source_id.clone()));
            continue;
        };
        issues.extend(compare_recheck(fence, recheck));
    }
    for recheck in actual.into_values() {
        issues.push(RecordError::UnexpectedRecheck(recheck.source_id.clone()));
    }
    issues.sort();
    issues.dedup();
    debug_assert!(expected_count <= plan.revision_fences.len());
    debug_assert!(issues.windows(2).all(|pair| pair[0] < pair[1]));
    RevisionComparison {
        current: issues.is_empty(),
        issues,
    }
}

fn validate_observation_bound(request: &RecordRequest) -> Option<RecordError> {
    (request.observations.len() > request.bounds.max_roots).then_some(RecordError::BoundExceeded {
        field: "root-observations",
        actual: request.observations.len(),
        maximum: request.bounds.max_roots,
    })
}

fn validate_observation(observation: &super::RootObservation) -> Vec<RecordError> {
    let mut issues = Vec::new();
    if observation.root.kind() != observation.source_kind {
        issues.push(RecordError::RootDomainMismatch {
            expected: observation.root.kind(),
            actual: observation.source_kind,
        });
    }
    if !observation.schema_validated {
        issues.push(RecordError::RootSchemaNotValidated(observation.root.kind()));
    }
    if !observation.inventory_complete {
        issues.push(RecordError::IncompleteInventory(observation.root.kind()));
    }
    if let ObservationStability::Mutable(fence) = &observation.stability
        && fence.root_kind != observation.root.kind()
    {
        issues.push(RecordError::FenceRootMismatch {
            root: observation.root.kind(),
            fence: fence.root_kind,
        });
    }
    debug_assert!(!issues.is_empty() || observation.root.kind() == observation.source_kind);
    debug_assert!(!issues.is_empty() || (observation.schema_validated && observation.inventory_complete));
    issues
}

fn compare_recheck(fence: &RevisionFence, recheck: &RevisionRecheck) -> Vec<RecordError> {
    let mut issues = Vec::new();
    if recheck.root_kind != fence.root_kind {
        issues.push(RecordError::FenceRootMismatch {
            root: fence.root_kind,
            fence: recheck.root_kind,
        });
    }
    if recheck.current_revision != fence.observed_revision {
        issues.push(RecordError::RevisionDrift {
            source_id: fence.source_id.clone(),
            expected: fence.observed_revision,
            actual: recheck.current_revision,
        });
    }
    if !recheck.inventory_complete {
        issues.push(RecordError::RecheckInventoryIncomplete(fence.source_id.clone()));
    }
    debug_assert!(!issues.is_empty() || recheck.root_kind == fence.root_kind);
    debug_assert!(
        !issues.is_empty() || (recheck.current_revision == fence.observed_revision && recheck.inventory_complete)
    );
    issues
}
