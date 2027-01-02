const SIGNATURE_THRESHOLD: usize = 1;
/// Committed fixture generations; the abandoned competitor never becomes a head.
pub const GENERATIONS: u64 = 3;
const ALLOW_RECOVERY: bool = false;
const REQUIRE_INDEPENDENT_RECOVERY: bool = true;

/// Exact head-policy projection; only the policy's self-reference is excluded.
pub fn policy() -> super::Result<(molten_core::world_head::TipPolicy, Vec<u8>)> {
    let classes = std::collections::BTreeSet::from([molten_core::world_head::TipBranchClass::Local]);
    let purposes = std::collections::BTreeSet::from([
        molten_core::world_head::TipPurpose::Create,
        molten_core::world_head::TipPurpose::Advance,
    ]);
    let roles = std::collections::BTreeSet::from([molten_core::world_head::TipSignerRole::Maintainer]);
    let bytes = packed(&molten::codec::record("molten-private-witness-head-policy-v1", vec![
        molten::codec::sequence(classes.iter().map(|value| molten::codec::string(value.as_str())).collect()),
        molten::codec::sequence(purposes.iter().map(|value| molten::codec::string(value.as_str())).collect()),
        molten::codec::sequence(roles.iter().map(|value| molten::codec::string(value.as_str())).collect()),
        molten::codec::u64_value(SIGNATURE_THRESHOLD as u64),
        molten::codec::u64_value(molten_core::world_head::MAX_WORLD_HEAD_CONFLICTS as u64),
        molten::codec::bool_value(molten::codec::BooleanAtom::from(ALLOW_RECOVERY)),
        molten::codec::bool_value(molten::codec::BooleanAtom::from(REQUIRE_INDEPENDENT_RECOVERY)),
    ]))?;
    let policy_ref = molten_core::world_head::WorldHeadPolicyRef::new(molten::codec::content_ref_from_bytes(&bytes))
        .map_err(|error| format!("canonical policy digest: {error:?}"))?;
    debug_assert!(!bytes.is_empty());
    debug_assert!(!policy_ref.as_str().is_empty());
    Ok((
        molten_core::world_head::TipPolicy {
            policy_ref,
            allowed_branch_classes: classes,
            allowed_purposes: purposes,
            allowed_signer_roles: roles,
            signature_threshold: SIGNATURE_THRESHOLD,
            max_conflicts: molten_core::world_head::MAX_WORLD_HEAD_CONFLICTS,
            allow_recovery: ALLOW_RECOVERY,
            require_independent_recovery_currentness: REQUIRE_INDEPENDENT_RECOVERY,
        },
        bytes,
    ))
}

/// An opaque content-addressed fixture, deliberately not a captured WorldCommit.
pub fn commit(generation: u64) -> super::Result<(molten_core::world_commit::WorldCommitRef, Vec<u8>)> {
    let mut payload = commit_step(1, None)?;
    for step in 2..=generation {
        payload = commit_step(step, Some(&payload.0))?;
    }
    Ok(payload)
}

fn commit_step(
    generation: u64,
    parent: Option<&molten_core::world_commit::WorldCommitRef>,
) -> super::Result<(molten_core::world_commit::WorldCommitRef, Vec<u8>)> {
    let parents = parent.map_or_else(Vec::new, |parent| vec![molten::codec::string(parent.as_str())]);
    let bytes = packed(&molten::codec::record("molten-private-witness-opaque-commit-v1", vec![
        molten::codec::string("opaque-artifact-only-not-world-capture-or-admission"),
        molten::codec::u64_value(generation),
        molten::codec::sequence(parents),
        molten::codec::record("fixture-state", vec![molten::codec::u64_value(generation)]),
    ]))?;
    let reference = molten_core::world_commit::WorldCommitRef::new(molten::codec::content_ref_from_bytes(&bytes))
        .map_err(|error| format!("canonical opaque fixture digest: {error:?}"))?;
    Ok((reference, bytes))
}

/// Opaque competing successor payload whose external reservation is explicitly orphaned.
pub fn abandoned(generation: u64) -> super::Result<(molten_core::world_commit::WorldCommitRef, Vec<u8>)> {
    let parent = commit(generation.checked_sub(1).ok_or("abandoned competitor needs a predecessor")?)?.0;
    let bytes = packed(&molten::codec::record("molten-private-witness-opaque-commit-v1", vec![
        molten::codec::string("opaque-abandoned-competitor-never-staged-or-published"),
        molten::codec::u64_value(generation),
        molten::codec::sequence(vec![molten::codec::string(parent.as_str())]),
        molten::codec::record("fixture-state", vec![molten::codec::string("abandoned")]),
    ]))?;
    let reference = molten_core::world_commit::WorldCommitRef::new(molten::codec::content_ref_from_bytes(&bytes))
        .map_err(|error| format!("canonical opaque fixture digest: {error:?}"))?;
    Ok((reference, bytes))
}

pub fn crypto_config(kind: &str) -> super::Result<(String, Vec<u8>)> {
    let bytes = packed(&molten::codec::record("molten-private-witness-crypto-config-v1", vec![
        molten::codec::string(kind),
        molten::codec::string("ed25519"),
        molten::codec::string("private-same-host-nonproduction-fixture"),
    ]))?;
    Ok((molten::codec::content_ref_from_bytes(&bytes), bytes))
}

pub fn materialize(root: &molten::node_state::DirectoryRoot) -> super::Result<()> {
    root.write_new(&molten::node_state::RelativePath::parse("pilot-head-policy.preserves")?, &policy()?.1)?;
    for generation in 1..=GENERATIONS {
        let path = molten::node_state::RelativePath::parse(&format!("pilot-opaque-commit-{generation}.preserves"))?;
        root.write_new(&path, &commit(generation)?.1)?;
    }
    let path = molten::node_state::RelativePath::parse(&format!("pilot-abandoned-commit-{GENERATIONS}.preserves"))?;
    root.write_new(&path, &abandoned(GENERATIONS)?.1)?;
    for kind in [
        "private-pilot-ed25519",
        "private-pilot-entropy",
        "private-pilot-backend",
    ] {
        let path = molten::node_state::RelativePath::parse(&format!("{kind}.preserves"))?;
        root.write_new(&path, &crypto_config(kind)?.1)?;
    }
    Ok(())
}

fn packed(value: &preserves::IOValue) -> super::Result<Vec<u8>> {
    Ok(molten::codec::canonical_bytes(value)?)
}
