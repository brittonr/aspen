use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const WORLD_COMMIT_SCHEMA_CONTEXT: &str = "onixresearch.molten.world-distribution.commit-schema.v1";

pub(super) fn validate_projection_bounds(input: &ReplicaDagProjectionInput, issues: &mut Vec<ReplicaMeshIssue>) {
    let object_count = input.commits.len().saturating_add(input.roots.len());
    if object_count == 0 || object_count > MAX_WORLD_DISTRIBUTION_OBJECTS {
        issues.push(ReplicaMeshIssue::ObjectLimitExceeded);
    }
    if input.bounds.max_closure_objects == 0 || input.bounds.max_closure_objects > MAX_WORLD_DISTRIBUTION_OBJECTS {
        issues.push(ReplicaMeshIssue::InvalidBounds("max-closure-objects"));
    }
    if object_count > input.bounds.max_closure_objects {
        issues.push(ReplicaMeshIssue::ObjectLimitExceeded);
    }
}

pub(super) fn validate_commit(
    commit: &ReplicaCommitObject,
    bounds: &crate::world_commit::RevisionBounds,
    issues: &mut Vec<ReplicaMeshIssue>,
) {
    match crate::world_commit::identify_revision(&commit.canonical_bytes) {
        Ok(identity) if identity == commit.commit_ref => {}
        Ok(_) | Err(_) => {
            issues.push(ReplicaMeshIssue::CommitIdentityMismatch(commit.commit_ref.as_str().to_string()));
        }
    }
    match crate::world_commit::validate_and_normalize_base(&commit.core, bounds) {
        Ok(normalized) if normalized == commit.core => {}
        Ok(_) => issues.push(ReplicaMeshIssue::NonCanonicalCommitCore(commit.commit_ref.as_str().to_string())),
        Err(core_issues) => {
            issues.push(ReplicaMeshIssue::CommitCoreInvalid(format!("{}:{core_issues:?}", commit.commit_ref)))
        }
    }
}

pub(super) fn validate_dependencies(
    commits: &alloc::collections::BTreeMap<crate::world_commit::WorldCommitRef, &ReplicaCommitObject>,
    roots: &alloc::collections::BTreeMap<crate::world_commit::RevisionRootRef, &ReplicaRootObject>,
    issues: &mut Vec<ReplicaMeshIssue>,
) {
    issues.extend(
        commits
            .values()
            .flat_map(|commit| commit.core.parents.iter())
            .filter(|parent| !commits.contains_key(*parent))
            .map(|parent| ReplicaMeshIssue::MissingParent(parent.as_str().to_string())),
    );
    issues.extend(
        commits
            .values()
            .flat_map(|commit| commit.core.roots.iter())
            .filter(|root| !roots.contains_key(*root))
            .map(|root| ReplicaMeshIssue::MissingRoot(root.as_str().to_string())),
    );
}

pub(super) struct ByteAdd {
    pub(super) current: u64,
    pub(super) additional: u64,
}

pub(super) fn add_bytes(add: ByteAdd) -> Result<u64, Vec<ReplicaMeshIssue>> {
    let total = add.current.checked_add(add.additional).ok_or_else(|| vec![ReplicaMeshIssue::ByteLimitExceeded])?;
    if total > MAX_WORLD_DISTRIBUTION_BYTES {
        return Err(vec![ReplicaMeshIssue::ByteLimitExceeded]);
    }
    Ok(total)
}

pub(super) fn replica_object_to_dag(
    object: &ReplicaObjectRef,
) -> Result<crate::dag_sync::GraphObjectRef, ReplicaMeshIssue> {
    crate::dag_sync::DagNodeRef::new(object.as_str().to_string())
        .map(crate::dag_sync::GraphObjectRef::Node)
        .map_err(|issue| ReplicaMeshIssue::DagReferenceInvalid(format!("node:{issue:?}")))
}

pub(super) fn node_ref(value: &str) -> Result<crate::dag_sync::DagNodeRef, Vec<ReplicaMeshIssue>> {
    crate::dag_sync::DagNodeRef::new(value.to_string())
        .map_err(|issue| vec![ReplicaMeshIssue::DagReferenceInvalid(format!("node:{issue:?}"))])
}

pub(super) fn root_ref(value: &str) -> Result<crate::dag_sync::DagRootRef, Vec<ReplicaMeshIssue>> {
    crate::dag_sync::DagRootRef::new(value.to_string())
        .map_err(|issue| vec![ReplicaMeshIssue::DagReferenceInvalid(format!("root:{issue:?}"))])
}

pub(super) fn commit_schema_ref() -> Result<crate::dag_sync::DagSchemaRef, ReplicaMeshIssue> {
    let mut hasher = blake3::Hasher::new_derive_key(WORLD_COMMIT_SCHEMA_CONTEXT);
    let len_bytes = u64::try_from(crate::world_commit::WORLD_COMMIT_SCHEMA.len())
        .map_err(|_| ReplicaMeshIssue::DagReferenceInvalid("schema-length".to_string()))?;
    hasher.update(&len_bytes.to_be_bytes());
    hasher.update(crate::world_commit::WORLD_COMMIT_SCHEMA.as_bytes());
    crate::dag_sync::DagSchemaRef::new(format!("blake3:{}", hasher.finalize().to_hex()))
        .map_err(|issue| ReplicaMeshIssue::DagReferenceInvalid(format!("schema:{issue:?}")))
}

pub(super) fn normalize_issues(mut issues: Vec<ReplicaMeshIssue>) -> Vec<ReplicaMeshIssue> {
    issues.sort();
    issues.dedup();
    issues
}

pub(super) fn duplicate_commit_issue(commit_ref: &crate::world_commit::WorldCommitRef) -> ReplicaMeshIssue {
    ReplicaMeshIssue::DuplicateCommit(commit_ref.as_str().to_string())
}

pub(super) fn duplicate_root_issue(root: &crate::world_commit::RevisionRootRef) -> ReplicaMeshIssue {
    ReplicaMeshIssue::DuplicateRoot(root.as_str().to_string())
}

pub(super) fn empty_root_issue(root: &crate::world_commit::RevisionRootRef) -> ReplicaMeshIssue {
    ReplicaMeshIssue::EmptyRootObject(root.as_str().to_string())
}
