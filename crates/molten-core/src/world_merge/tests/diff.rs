use super::super::*;
use super::support::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn diff_reports_equal_changed_unavailable_incompatible_and_excluded_roots() {
    // r[verify molten.world_merge.diff]
    let mut input = request();
    input.roots.push(WorldMergeRootInput {
        kind: crate::world_commit::RootKind::Schema,
        base: value(crate::world_commit::RootKind::Schema, "schema"),
        left: value(crate::world_commit::RootKind::Schema, "schema"),
        right: value(crate::world_commit::RootKind::Schema, "changed-schema"),
    });
    input.roots.push(WorldMergeRootInput {
        kind: crate::world_commit::RootKind::RuntimeProfile,
        base: value(crate::world_commit::RootKind::RuntimeProfile, "runtime"),
        left: value(crate::world_commit::RootKind::RuntimeProfile, "runtime"),
        right: WorldMergeValue {
            available: false,
            ..value(crate::world_commit::RootKind::RuntimeProfile, "runtime")
        },
    });
    input.roots.push(WorldMergeRootInput {
        kind: crate::world_commit::RootKind::Policy,
        base: value(crate::world_commit::RootKind::Policy, "policy"),
        left: value(crate::world_commit::RootKind::Policy, "left-policy"),
        right: WorldMergeValue {
            schema_ref: Some(schema("other-policy-schema")),
            ..value(crate::world_commit::RootKind::Policy, "right-policy")
        },
    });
    input
        .profile
        .root_modes
        .insert(crate::world_commit::RootKind::Schema, WorldMergeMode::IdenticalOnly);
    input
        .profile
        .root_modes
        .insert(crate::world_commit::RootKind::RuntimeProfile, WorldMergeMode::IdenticalOnly);
    input
        .profile
        .root_modes
        .insert(crate::world_commit::RootKind::Policy, WorldMergeMode::IdenticalOnly);

    let report = diff_world_roots(&input).expect("diff report");

    assert!(report.roots.contains(&WorldRootDiff {
        kind: crate::world_commit::RootKind::Artifact,
        class: WorldRootDiffClass::Equal,
    }));
    assert!(report.roots.contains(&WorldRootDiff {
        kind: crate::world_commit::RootKind::DurableState,
        class: WorldRootDiffClass::Changed,
    }));
    assert!(report.roots.contains(&WorldRootDiff {
        kind: crate::world_commit::RootKind::RuntimeProfile,
        class: WorldRootDiffClass::Unavailable,
    }));
    assert!(report.roots.contains(&WorldRootDiff {
        kind: crate::world_commit::RootKind::Policy,
        class: WorldRootDiffClass::Incompatible,
    }));

    input.profile.root_modes.remove(&crate::world_commit::RootKind::Schema);
    let excluded = diff_world_roots(&input).expect("excluded diff");
    assert!(excluded.roots.contains(&WorldRootDiff {
        kind: crate::world_commit::RootKind::Schema,
        class: WorldRootDiffClass::ProfileExcluded,
    }));
}

#[test]
fn absent_and_duplicate_inputs_are_never_reported_as_equal() {
    // r[verify molten.world_merge.diff]
    let mut input = request();
    input.roots[0].base.root = None;
    input.roots[0].left.root = None;
    input.roots[0].right.root = None;
    let report = diff_world_roots(&input).expect("absent diff");
    assert_eq!(report.roots[0].class, WorldRootDiffClass::Absent);

    input.roots.push(input.roots[0].clone());
    assert!(
        diff_world_roots(&input)
            .expect_err("duplicate root denied")
            .contains(&WorldMergeIssue::DuplicateRoot)
    );
}

#[test]
fn branch_creation_and_deletion_are_classified_as_changes_not_absence() {
    // r[verify molten.world_commit.merge_conservative_precedence_and_full_graph_closure]
    let artifact_schema = || Some(schema("artifact-schema"));
    let classify = |base: WorldMergeValue, left: WorldMergeValue, right: WorldMergeValue| {
        let mut input = request();
        input.roots[0] = WorldMergeRootInput {
            kind: crate::world_commit::RootKind::Artifact,
            base,
            left,
            right,
        };
        diff_world_roots(&input).expect("diff report").roots[0].class
    };
    let present = |label: &str| value(crate::world_commit::RootKind::Artifact, label);

    // One-sided deletion and one-sided creation.
    assert_eq!(
        classify(present("artifact"), absent(artifact_schema()), present("artifact")),
        WorldRootDiffClass::Changed
    );
    assert_eq!(
        classify(absent(artifact_schema()), present("created"), absent(artifact_schema())),
        WorldRootDiffClass::Changed
    );
    // Concurrent creation of different roots, and deletion against update.
    assert_eq!(
        classify(absent(artifact_schema()), present("left-created"), present("right-created")),
        WorldRootDiffClass::Changed
    );
    assert_eq!(
        classify(present("artifact"), absent(artifact_schema()), present("updated")),
        WorldRootDiffClass::Changed
    );
    // Both sides create the same root; a shared deletion is still a change, never equality.
    assert_eq!(
        classify(absent(artifact_schema()), present("created"), present("created")),
        WorldRootDiffClass::Equal
    );
    assert_eq!(
        classify(present("artifact"), absent(artifact_schema()), absent(artifact_schema())),
        WorldRootDiffClass::Changed
    );
    // Created roots with different schemas are incompatible, not absent.
    let other_schema = WorldMergeValue {
        schema_ref: Some(schema("other-artifact-schema")),
        ..present("right-created")
    };
    assert_eq!(
        classify(absent(artifact_schema()), present("left-created"), other_schema),
        WorldRootDiffClass::Incompatible
    );
}
