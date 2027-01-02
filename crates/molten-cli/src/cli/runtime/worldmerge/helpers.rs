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
