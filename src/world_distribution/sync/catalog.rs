use crate::world_commit::WorldCommitPublicationPort;
use crate::world_commit::WorldImmutableObjectPort;

pub fn load_replica_dag_projection<S>(
    store: &S,
    requested: &molten_core::world_commit::WorldCommitRef,
    bounds: &molten_core::world_commit::RevisionBounds,
) -> crate::failures::Result<molten_core::world_distribution::ReplicaDagProjection>
where
    S: WorldCommitPublicationPort + WorldImmutableObjectPort,
{
    if bounds.max_closure_objects == 0
        || bounds.max_closure_objects > molten_core::world_distribution::MAX_WORLD_DISTRIBUTION_OBJECTS
    {
        return Err(crate::failures::Failure::invalid_harness(
            "world distribution store bounds exceed the supported object cohort",
        ));
    }
    let mut pending = std::collections::VecDeque::from([requested.clone()]);
    let mut seen_commits = std::collections::BTreeSet::new();
    let mut commits = Vec::new();
    let mut roots = std::collections::BTreeMap::new();
    while let Some(commit_ref) = pending.pop_front() {
        if !seen_commits.insert(commit_ref.clone()) {
            continue;
        }
        if seen_commits.len().saturating_add(roots.len()) > bounds.max_closure_objects {
            return Err(crate::failures::Failure::invalid_harness(
                "world distribution closure exceeds its object bound",
            ));
        }
        let bytes = store.read_commit(&commit_ref).map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("world distribution commit read failed: {error}"))
        })?;
        let canonical = crate::world_commit::parse_canonical_revision_with_ref(&bytes, &commit_ref, bounds)?;
        collect_commit_roots(store, &canonical.core.roots, &mut roots)?;
        pending.extend(canonical.core.parents.iter().cloned());
        crate::bounded::push(
            &mut commits,
            molten_core::world_distribution::ReplicaCommitObject {
                commit_ref,
                core: canonical.core,
                canonical_bytes: bytes,
            },
            bounds.max_closure_objects,
            "world distribution closure commits",
        )?;
    }
    let input = molten_core::world_distribution::ReplicaDagProjectionInput {
        requested: requested.clone(),
        commits,
        roots: roots.into_values().collect(),
        bounds: bounds.clone(),
    };
    let projection = molten_core::world_distribution::project_replica_dag(&input).map_err(|issues| {
        crate::failures::Failure::invalid_harness(format!("world distribution projection denied: {issues:?}"))
    })?;
    debug_assert!(!input.commits.is_empty());
    debug_assert!(input.commits.len().saturating_add(input.roots.len()) <= bounds.max_closure_objects);
    Ok(projection)
}

fn collect_commit_roots<S: WorldImmutableObjectPort>(
    store: &S,
    commit_roots: &[molten_core::world_commit::RevisionRootRef],
    roots: &mut std::collections::BTreeMap<
        molten_core::world_commit::RevisionRootRef,
        molten_core::world_distribution::ReplicaRootObject,
    >,
) -> crate::failures::Result<()> {
    let schema_root = commit_roots
        .iter()
        .find(|root| root.kind() == molten_core::world_commit::RootKind::Schema)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("world commit has no schema root"))?;
    let schema_ref = molten_core::dag_sync::DagSchemaRef::new(schema_root.as_str().to_string()).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("world root schema ref is invalid: {error:?}"))
    })?;
    for root in commit_roots {
        let root_bytes = store.read_root(root).map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("world distribution root read failed: {error}"))
        })?;
        let encoded_bytes = u64::try_from(root_bytes.len())
            .map_err(|_| crate::failures::Failure::invalid_harness("world root size exceeds u64"))?;
        let descriptor = molten_core::world_distribution::ReplicaRootObject {
            root: root.clone(),
            schema_ref: schema_ref.clone(),
            encoded_bytes,
        };
        if let Some(existing) = roots.insert(root.clone(), descriptor.clone())
            && existing != descriptor
        {
            return Err(crate::failures::Failure::invalid_harness(
                "one world root was observed under incompatible schema descriptors",
            ));
        }
    }
    debug_assert!(roots.contains_key(schema_root));
    debug_assert_eq!(schema_root.kind(), molten_core::world_commit::RootKind::Schema);
    Ok(())
}
