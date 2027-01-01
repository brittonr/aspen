#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.world_commit.core]
// r[impl molten.world_commit.typed_roots]
pub fn validate_and_normalize_core(
    core: &super::WorldCommitCore,
    bounds: &super::WorldCommitBounds,
) -> Result<super::WorldCommitCore, Vec<super::CaptureIssue>> {
    let mut issues = validate_bounds(bounds);
    validate_collection_bounds(core, bounds, &mut issues);
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return Err(issues);
    }
    validate_profile(&core.profile, &mut issues);
    validate_parents(core, &mut issues);
    validate_roots(core, &mut issues);
    validate_completeness(core, &mut issues);
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return Err(issues);
    }
    let mut normalized = core.clone();
    normalized.parents.sort();
    normalized
        .roots
        .sort_by(|left, right| left.kind().cmp(&right.kind()).then_with(|| left.as_str().cmp(right.as_str())));
    normalized.completeness.required_roots.sort();
    Ok(normalized)
}

pub fn validate_bounds(bounds: &super::WorldCommitBounds) -> Vec<super::CaptureIssue> {
    let mut issues = Vec::new();
    validate_bound("max-parents", bounds.max_parents, super::MAX_WORLD_COMMIT_PARENTS, &mut issues);
    validate_bound("max-roots", bounds.max_roots, super::MAX_WORLD_COMMIT_ROOTS, &mut issues);
    validate_bound(
        "max-revision-fences",
        bounds.max_revision_fences,
        super::MAX_WORLD_COMMIT_REVISION_FENCES,
        &mut issues,
    );
    validate_bound(
        "max-closure-objects",
        bounds.max_closure_objects,
        super::MAX_WORLD_COMMIT_CLOSURE_OBJECTS,
        &mut issues,
    );
    issues
}

fn validate_bound(field: &'static str, value: usize, hard_limit: usize, issues: &mut Vec<super::CaptureIssue>) {
    if value == 0 {
        issues.push(super::CaptureIssue::ZeroBound(field));
    } else if value > hard_limit {
        issues.push(super::CaptureIssue::BoundAboveHardLimit {
            field,
            actual: value,
            maximum: hard_limit,
        });
    }
}

fn validate_profile(profile: &super::SnapshotProfile, issues: &mut Vec<super::CaptureIssue>) {
    match (profile.kind, profile.cohort_ref.is_some()) {
        (super::SnapshotProfileKind::Logical, true) => issues.push(super::CaptureIssue::LogicalProfileHasCohort),
        (super::SnapshotProfileKind::Opaque | super::SnapshotProfileKind::Mixed, false) => {
            issues.push(super::CaptureIssue::OpaqueProfileMissingCohort);
        }
        _ => {}
    }
}

fn validate_collection_bounds(
    core: &super::WorldCommitCore,
    bounds: &super::WorldCommitBounds,
    issues: &mut Vec<super::CaptureIssue>,
) {
    if core.parents.len() > bounds.max_parents {
        issues.push(super::CaptureIssue::BoundExceeded {
            field: "parents",
            actual: core.parents.len(),
            maximum: bounds.max_parents,
        });
    }
    if core.roots.len() > bounds.max_roots {
        issues.push(super::CaptureIssue::BoundExceeded {
            field: "roots",
            actual: core.roots.len(),
            maximum: bounds.max_roots,
        });
    }
}

fn validate_parents(core: &super::WorldCommitCore, issues: &mut Vec<super::CaptureIssue>) {
    let mut seen = alloc::collections::BTreeSet::new();
    issues.extend(
        core.parents
            .iter()
            .filter(|parent| !seen.insert(parent.as_str()))
            .map(|parent| super::CaptureIssue::DuplicateParent(parent.as_str().to_string())),
    );
}

fn validate_roots(core: &super::WorldCommitCore, issues: &mut Vec<super::CaptureIssue>) {
    let required = core.profile.kind.required_roots();
    let mut seen_kinds = alloc::collections::BTreeSet::new();
    let mut seen_refs = alloc::collections::BTreeSet::new();
    for root in &core.roots {
        let kind = root.kind();
        if !seen_kinds.insert(kind) {
            issues.push(super::CaptureIssue::DuplicateRootKind(kind));
        }
        if !seen_refs.insert(root.as_str()) {
            issues.push(duplicate_root_ref_issue(root));
        }
        if !required.contains(&kind) && kind != super::RootKind::AuthorityObservation {
            issues.push(super::CaptureIssue::UnexpectedRoot(kind));
        }
    }
    for kind in required {
        if !seen_kinds.contains(kind) {
            issues.push(super::CaptureIssue::MissingRequiredRoot(*kind));
        }
    }
}

fn duplicate_root_ref_issue(root: &super::WorldRootRef) -> super::CaptureIssue {
    super::CaptureIssue::DuplicateRootRef(root.as_str().to_string())
}

fn validate_completeness(core: &super::WorldCommitCore, issues: &mut Vec<super::CaptureIssue>) {
    let mut expected = super::CompletenessClaim::for_profile(core.profile.kind).required_roots;
    expected.sort();
    let mut actual = core.completeness.required_roots.clone();
    actual.sort();
    if actual != expected {
        issues.push(super::CaptureIssue::CompletenessMismatch);
    }
}

pub fn root_for_kind(roots: &[super::WorldRootRef], kind: super::RootKind) -> Option<&super::WorldRootRef> {
    roots.iter().find(|root| root.kind() == kind)
}

pub const fn replay_class(kind: super::RootKind) -> super::RootReplayClass {
    match kind {
        super::RootKind::Artifact
        | super::RootKind::Schema
        | super::RootKind::RuntimeProfile
        | super::RootKind::Policy => super::RootReplayClass::VerifyOnly,
        super::RootKind::AuthorityObservation => super::RootReplayClass::HistoricalEvidenceOnly,
        super::RootKind::OpaqueMachineSnapshot => super::RootReplayClass::RestoreOpaqueState,
        super::RootKind::DurableState
        | super::RootKind::Tasks
        | super::RootKind::History
        | super::RootKind::Effects
        | super::RootKind::Scheduler
        | super::RootKind::Time
        | super::RootKind::Entropy => super::RootReplayClass::ReplayLogicalState,
    }
}

pub(crate) fn validate_parent_edges(
    commit_ref: &super::WorldCommitRef,
    parents: &[super::WorldCommitRef],
    bounds: &super::WorldCommitBounds,
    issues: &mut Vec<super::ClosureIssue>,
) {
    if parents.len() > bounds.max_parents {
        issues.push(super::ClosureIssue::ParentEdgeBoundExceeded {
            commit_ref: commit_ref.as_str().to_string(),
            actual: parents.len(),
            maximum: bounds.max_parents,
        });
    }
    let mut seen = alloc::collections::BTreeSet::new();
    issues.extend(parents.iter().filter(|parent| !seen.insert(*parent)).map(|parent| {
        super::ClosureIssue::DuplicateParentEdge {
            commit_ref: commit_ref.as_str().to_string(),
            parent_ref: parent.as_str().to_string(),
        }
    }));
}

pub(crate) fn protocol_bounds() -> super::WorldCommitBounds {
    super::WorldCommitBounds {
        max_parents: super::MAX_WORLD_COMMIT_PARENTS,
        max_roots: super::MAX_WORLD_COMMIT_ROOTS,
        max_revision_fences: super::MAX_WORLD_COMMIT_REVISION_FENCES,
        max_closure_objects: super::MAX_WORLD_COMMIT_CLOSURE_OBJECTS,
    }
}

const WORLD_COMMIT_HASH_CONTEXT: &str = "onixresearch.molten.world-commit.identity.v1";
const WORLD_COMMIT_FRAME_VERSION: &[u8] = b"molten-world-commit-frame-v1";
const FRAME_SEPARATOR: &[u8] = &[0];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldCommitIdentityIssue {
    EmptyCanonicalBytes,
    CanonicalBytesExceeded { actual: usize, maximum: usize },
    ByteLengthOverflow,
    InvalidDerivedReference,
}

// r[impl molten.world_commit.core]
pub fn identify_world_commit(
    canonical_preserves_bytes: &[u8],
) -> Result<super::WorldCommitRef, WorldCommitIdentityIssue> {
    if canonical_preserves_bytes.is_empty() {
        return Err(WorldCommitIdentityIssue::EmptyCanonicalBytes);
    }
    if canonical_preserves_bytes.len() > super::MAX_WORLD_COMMIT_CANONICAL_BYTES {
        return Err(WorldCommitIdentityIssue::CanonicalBytesExceeded {
            actual: canonical_preserves_bytes.len(),
            maximum: super::MAX_WORLD_COMMIT_CANONICAL_BYTES,
        });
    }
    let byte_length =
        u64::try_from(canonical_preserves_bytes.len()).map_err(|_| WorldCommitIdentityIssue::ByteLengthOverflow)?;
    let mut hasher = blake3::Hasher::new_derive_key(WORLD_COMMIT_HASH_CONTEXT);
    hasher.update(WORLD_COMMIT_FRAME_VERSION);
    hasher.update(FRAME_SEPARATOR);
    hasher.update(&byte_length.to_be_bytes());
    hasher.update(canonical_preserves_bytes);
    super::WorldCommitRef::new(format!("blake3:{}", hasher.finalize().to_hex()))
        .map_err(|_| WorldCommitIdentityIssue::InvalidDerivedReference)
}
