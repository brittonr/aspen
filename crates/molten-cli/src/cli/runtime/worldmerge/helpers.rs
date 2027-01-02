use molten::world_commit::WorldCommitPublicationPort;

const MAX_ANCESTRY_COMMITS: usize = 4_096;

pub(super) struct ProfileRefs<'a> {
    pub(super) profile_ref: &'a str,
    pub(super) policy_ref: &'a str,
}

pub(super) fn conservative_profile(
    refs: ProfileRefs<'_>,
) -> molten::failures::Result<molten_core::world_merge::JoinProfile> {
    Ok(molten_core::world_merge::JoinProfile {
        profile_ref: molten_core::world_merge::WorldMergeProfileRef::new(refs.profile_ref.to_string()).map_err(
            |error| molten::failures::Failure::invalid_harness(format!("invalid merge profile ref: {error}")),
        )?,
        policy_ref: molten_core::world_merge::WorldMergePolicyRef::new(refs.policy_ref.to_string()).map_err(
            |error| molten::failures::Failure::invalid_harness(format!("invalid merge policy ref: {error}")),
        )?,
        root_modes: std::collections::BTreeMap::from([
            (molten_core::world_commit::RootKind::Artifact, molten_core::world_merge::JoinMode::IdenticalOnly),
            (molten_core::world_commit::RootKind::Schema, molten_core::world_merge::JoinMode::IdenticalOnly),
            (
                molten_core::world_commit::RootKind::DurableState,
                molten_core::world_merge::JoinMode::AncestorReplacement,
            ),
            (
                molten_core::world_commit::RootKind::RuntimeProfile,
                molten_core::world_merge::JoinMode::IdenticalOnly,
            ),
            (molten_core::world_commit::RootKind::Policy, molten_core::world_merge::JoinMode::IdenticalOnly),
        ]),
        migrations: std::collections::BTreeMap::new(),
        handlers: std::collections::BTreeMap::new(),
    })
}

pub(super) fn operator_world_bounds() -> molten_core::world_commit::RevisionBounds {
    molten_core::world_commit::RevisionBounds {
        max_parents: molten_core::world_commit::MAX_WORLD_COMMIT_PARENTS,
        max_roots: molten_core::world_commit::MAX_WORLD_COMMIT_ROOTS,
        max_revision_fences: molten_core::world_commit::MAX_WORLD_COMMIT_REVISION_FENCES,
        max_closure_objects: molten_core::world_commit::MAX_WORLD_COMMIT_CLOSURE_OBJECTS,
    }
}

pub(super) fn parse_commit_ref(value: &str) -> molten::failures::Result<molten_core::world_commit::WorldCommitRef> {
    molten_core::world_commit::WorldCommitRef::new(value.to_string())
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("invalid world commit ref: {error:?}")))
}

pub(super) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(super) fn load_commit(
    store: &molten::world_commit::LocalRevisionArchive,
    reference: &molten_core::world_commit::WorldCommitRef,
) -> molten::failures::Result<molten::world_commit::CanonicalRevision> {
    let bytes = store
        .read_commit(reference)
        .map_err(|error| molten::failures::Failure::invalid_harness(format!("world commit read failed: {error}")))?;
    molten::world_commit::parse_canonical_revision_with_ref(&bytes, reference, &operator_world_bounds())
}

pub(super) fn is_ancestor(
    store: &molten::world_commit::LocalRevisionArchive,
    ancestor: &molten_core::world_commit::WorldCommitRef,
    candidate: &molten::world_commit::CanonicalRevision,
) -> molten::failures::Result<bool> {
    if &candidate.commit_ref == ancestor {
        return Ok(true);
    }
    let mut queue = std::collections::VecDeque::from(candidate.core.parents.clone());
    let mut seen = std::collections::BTreeSet::new();
    while let Some(reference) = queue.pop_front() {
        if &reference == ancestor {
            return Ok(true);
        }
        if !seen.insert(reference.clone()) {
            continue;
        }
        if seen.len() > MAX_ANCESTRY_COMMITS {
            return Err(molten::failures::Failure::invalid_harness("world merge ancestry exceeds its bound"));
        }
        let parent = load_commit(store, &reference)?;
        queue.extend(parent.core.parents);
    }
    debug_assert!(seen.len() <= MAX_ANCESTRY_COMMITS, "ancestry traversal must stay within MAX_ANCESTRY_COMMITS");
    debug_assert!(!seen.contains(ancestor), "returning false implies ancestor was not visited");
    Ok(false)
}

pub(super) fn root_inputs(
    base: &molten::world_commit::CanonicalRevision,
    left: &molten::world_commit::CanonicalRevision,
    right: &molten::world_commit::CanonicalRevision,
) -> molten::failures::Result<Vec<molten_core::world_merge::JoinRootInput>> {
    let base_roots = roots_by_kind(base);
    let left_roots = roots_by_kind(left);
    let right_roots = roots_by_kind(right);
    let kinds = base_roots
        .keys()
        .chain(left_roots.keys())
        .chain(right_roots.keys())
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    let base_schema = schema_for(base)?;
    let left_schema = schema_for(left)?;
    let right_schema = schema_for(right)?;
    let inputs: Vec<_> = kinds
        .into_iter()
        .map(|kind| molten_core::world_merge::JoinRootInput {
            kind,
            base: merge_value(base_roots.get(&kind), base_schema.clone()),
            left: merge_value(left_roots.get(&kind), left_schema.clone()),
            right: merge_value(right_roots.get(&kind), right_schema.clone()),
        })
        .collect();
    debug_assert!(inputs.len() >= base_roots.len(), "join root inputs must cover all base root kinds");
    debug_assert!(inputs.len() >= left_roots.len(), "join root inputs must cover all left root kinds");
    Ok(inputs)
}

fn roots_by_kind(
    commit: &molten::world_commit::CanonicalRevision,
) -> std::collections::BTreeMap<molten_core::world_commit::RootKind, molten_core::world_commit::RevisionRootRef> {
    commit.core.roots.iter().map(|root| (root.kind(), root.clone())).collect()
}

fn schema_for(
    commit: &molten::world_commit::CanonicalRevision,
) -> molten::failures::Result<Option<molten_core::world_merge::WorldMergeSchemaRef>> {
    commit
        .core
        .roots
        .iter()
        .find(|root| root.kind() == molten_core::world_commit::RootKind::Schema)
        .map(|root| {
            molten_core::world_merge::WorldMergeSchemaRef::new(root.as_str().to_string()).map_err(|error| {
                molten::failures::Failure::invalid_harness(format!("invalid merge schema ref: {error}"))
            })
        })
        .transpose()
}

fn merge_value(
    root: Option<&molten_core::world_commit::RevisionRootRef>,
    schema_ref: Option<molten_core::world_merge::WorldMergeSchemaRef>,
) -> molten_core::world_merge::JoinValue {
    molten_core::world_merge::JoinValue {
        root: root.cloned(),
        schema_ref,
        available: true,
        canonical_bytes: None,
        keyed_values: std::collections::BTreeMap::new(),
    }
}
