//! Registry and ledger reach: dependents, search scopes, graph refs, visible short-id candidates,
//! and reference resolution.

use super::*;

type Failure = crate::failures::Failure;
type ShortIdResolution = molten_catalog_upgrades_core::inventory::ShortIdResolution;
type Set<T> = std::collections::BTreeSet<T>;

pub(super) fn insert_bounded<T: Ord>(values: &mut Set<T>, value: T, maximum: usize, label: &str) -> Result<()> {
    if !values.contains(&value) {
        crate::bounded::checked_count_sum(
            crate::bounded::CountSumBound {
                left: values.len(),
                right: 1,
                maximum,
            },
            label,
        )?;
        values.insert(value);
    }
    Ok(())
}

pub(super) fn direct_dependents(registry_root: &Path, artifact_ref: &str) -> Result<Vec<String>> {
    molten_catalog_upgrades_core::inventory::validate_ref(
        artifact_ref,
        molten_preserves_core::view::FieldLabel("catalog dependent ref"),
    )?;
    let mut dependents = Vec::new();
    for artifact in crate::objects::list_entries(registry_root, None)? {
        if artifact.dependency_refs.iter().any(|dependency| dependency == artifact_ref) {
            crate::bounded::push(&mut dependents, artifact.artifact_ref, MAX_CATALOG_REFS, "catalog dependents")?;
        }
    }
    dependents.sort();
    Ok(dependents)
}

#[derive(Clone, Copy)]
pub(super) struct TraversalEdges {
    pub(super) is_including_dependencies: bool,
    pub(super) is_including_dependents: bool,
}

/// The refs reachable from `root_refs` through dependencies and/or dependents.
pub(super) fn scoped_refs(registry_root: &Path, root_refs: &[String], edges: TraversalEdges) -> Result<Set<String>> {
    molten_catalog_upgrades_core::inventory::validate_refs(root_refs, "catalog scope ref")?;
    let mut scoped = Set::new();
    crate::bounded::ensure_count_at_most(
        crate::bounded::CountBound {
            count: root_refs.len(),
            maximum: MAX_CATALOG_REFS,
        },
        "catalog scope roots",
    )?;
    let mut frontier = root_refs.to_vec();
    while let Some(current) = frontier.pop() {
        if scoped.contains(&current) {
            continue;
        }
        insert_bounded(&mut scoped, current.clone(), MAX_CATALOG_REFS, "catalog scoped refs")?;
        let mut next = Vec::new();
        if edges.is_including_dependencies
            && let Ok(dependencies) = crate::objects::direct_dependencies(registry_root, &current)
        {
            next.extend(dependencies);
        }
        if edges.is_including_dependents
            && let Ok(dependents) = direct_dependents(registry_root, &current)
        {
            next.extend(dependents);
        }
        for reference in next {
            crate::bounded::push(&mut frontier, reference, MAX_CATALOG_REFS, "catalog scope frontier")?;
        }
    }
    debug_assert!(scoped.len() <= MAX_CATALOG_REFS);
    debug_assert!(root_refs.iter().all(|reference| scoped.contains(reference)));
    Ok(scoped)
}

/// The refs a dependency or dependent query on `full_ref` returns, before visibility.
pub(super) fn graph_refs(registry_root: &Path, full_ref: &str, operation: SubjectOperation) -> Result<Vec<String>> {
    let subject = [full_ref.to_string()];
    let without_subject = |refs: Vec<String>| refs.into_iter().filter(|item| item != full_ref).collect::<Vec<_>>();
    match operation {
        SubjectOperation::Dependencies { transitive: true } => {
            Ok(without_subject(crate::objects::dependency_closure(registry_root, &subject)?.closure_refs))
        }
        SubjectOperation::Dependencies { transitive: false } => {
            crate::objects::direct_dependencies(registry_root, full_ref)
        }
        SubjectOperation::Dependents { transitive: true } => {
            Ok(without_subject(crate::objects::impact_refs(registry_root, &subject)?))
        }
        SubjectOperation::Dependents { transitive: false }
        | SubjectOperation::View { .. }
        | SubjectOperation::Impact { .. }
        | SubjectOperation::Receipts => direct_dependents(registry_root, full_ref),
    }
}

fn visible_candidate_refs(
    registry_root: &Path,
    ledger_root: Option<&Path>,
    visibility: &VisibilityInput,
) -> Result<Vec<String>> {
    let hidden = molten_catalog_upgrades_core::inventory::hidden_set(visibility);
    let label = "catalog visible candidates";
    let mut candidates = Set::new();
    for artifact in crate::objects::list_entries(registry_root, None)? {
        if !hidden.contains(&artifact.artifact_ref) {
            insert_bounded(&mut candidates, artifact.artifact_ref, MAX_CATALOG_REFS, label)?;
        }
    }
    for entry in ledger_root.map(crate::journal::list_artifacts).transpose()?.unwrap_or_default() {
        if !hidden.contains(&entry.artifact_ref) {
            insert_bounded(&mut candidates, entry.artifact_ref, MAX_CATALOG_REFS, label)?;
        }
    }
    let mut candidate_refs = Vec::new();
    crate::bounded::extend(&mut candidate_refs, &candidates.into_iter().collect::<Vec<_>>(), MAX_CATALOG_REFS, label)?;
    Ok(candidate_refs)
}

pub(super) fn resolve_short_id(
    registry_root: &Path,
    ledger_root: Option<&Path>,
    input: &ShortIdInput,
) -> Result<ShortIdResolution> {
    molten_catalog_upgrades_core::inventory::validate_visibility(&input.visibility)?;
    molten_catalog_upgrades_core::inventory::validate_non_empty(
        &input.prefix,
        molten_preserves_core::view::FieldLabel("catalog short id prefix"),
    )?;
    let candidates = visible_candidate_refs(registry_root, ledger_root, &input.visibility)?;
    Ok(molten_catalog_upgrades_core::inventory::resolve_short_id(input, candidates)?)
}

/// The full ref `reference` names, expanding a short id over the visible refs.
pub(super) fn resolve_reference(
    registry_root: &Path,
    ledger_root: Option<&Path>,
    reference: &str,
    visibility: &VisibilityInput,
) -> Result<String> {
    if let Some(full_ref) = molten_catalog_upgrades_core::inventory::full_reference(reference, visibility)? {
        return Ok(full_ref);
    }
    let resolution = resolve_short_id(registry_root, ledger_root, &ShortIdInput {
        prefix: reference.to_string(),
        min_chars: DEFAULT_SHORT_ID_MIN_LENGTH,
        visibility: visibility.clone(),
    })?;
    resolution
        .full_ref
        .ok_or_else(|| Failure::invalid_harness(format!("short id {reference} did not resolve")))
}
