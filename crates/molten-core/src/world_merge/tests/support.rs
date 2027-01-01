use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(super) fn commit(label: &str) -> crate::world_commit::WorldCommitRef {
    crate::world_commit::WorldCommitRef::new(reference(label)).expect("commit ref")
}

pub(super) fn root(kind: crate::world_commit::RootKind, label: &str) -> crate::world_commit::WorldRootRef {
    crate::world_commit::WorldRootRef::parse(kind, reference(label)).expect("root ref")
}

pub(super) fn schema(label: &str) -> WorldMergeSchemaRef {
    WorldMergeSchemaRef::new(reference(label)).expect("schema ref")
}

pub(super) fn value(kind: crate::world_commit::RootKind, label: &str) -> WorldMergeValue {
    WorldMergeValue {
        root: Some(root(kind, label)),
        schema_ref: Some(schema(&format!("{}-schema", kind.as_str()))),
        available: true,
        canonical_bytes: Some(label.as_bytes().to_vec()),
        keyed_values: std::collections::BTreeMap::new(),
    }
}

pub(super) fn keyed(label: &str, entries: &[(&str, &str)]) -> WorldMergeValue {
    WorldMergeValue {
        root: Some(root(crate::world_commit::RootKind::DurableState, label)),
        schema_ref: Some(schema("durable-schema")),
        available: true,
        canonical_bytes: None,
        keyed_values: entries.iter().map(|(key, value)| ((*key).to_string(), value.as_bytes().to_vec())).collect(),
    }
}

pub(super) fn absent(schema_ref: Option<WorldMergeSchemaRef>) -> WorldMergeValue {
    WorldMergeValue {
        root: None,
        schema_ref,
        available: true,
        canonical_bytes: None,
        keyed_values: std::collections::BTreeMap::new(),
    }
}

pub(super) fn profile() -> WorldMergeProfile {
    WorldMergeProfile {
        profile_ref: WorldMergeProfileRef::new(reference("merge-profile")).expect("profile ref"),
        policy_ref: WorldMergePolicyRef::new(reference("merge-policy")).expect("policy ref"),
        root_modes: std::collections::BTreeMap::from([
            (crate::world_commit::RootKind::Artifact, WorldMergeMode::IdenticalOnly),
            (crate::world_commit::RootKind::DurableState, WorldMergeMode::AncestorReplacement),
        ]),
        migrations: std::collections::BTreeMap::new(),
        handlers: std::collections::BTreeMap::new(),
    }
}

pub(super) fn request() -> WorldMergeRequest {
    WorldMergeRequest {
        base_head: commit("base"),
        source_heads: vec![commit("left"), commit("right")],
        common_ancestor_verified: true,
        common_ancestor_ambiguous: false,
        roots: vec![
            WorldMergeRootInput {
                kind: crate::world_commit::RootKind::Artifact,
                base: value(crate::world_commit::RootKind::Artifact, "artifact"),
                left: value(crate::world_commit::RootKind::Artifact, "artifact"),
                right: value(crate::world_commit::RootKind::Artifact, "artifact"),
            },
            WorldMergeRootInput {
                kind: crate::world_commit::RootKind::DurableState,
                base: value(crate::world_commit::RootKind::DurableState, "base-state"),
                left: value(crate::world_commit::RootKind::DurableState, "left-state"),
                right: value(crate::world_commit::RootKind::DurableState, "base-state"),
            },
        ],
        profile: profile(),
        bounds: WorldMergeBounds::standard(),
    }
}
