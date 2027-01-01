use super::super::*;
use super::support::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn delta_reports_equal_changed_unavailable_incompatible_and_excluded_roots() {
    // r[verify molten.world_merge.diff]
    let mut input = request();
    input.roots.push(JoinRootInput {
        kind: crate::world_commit::RootKind::Schema,
        base: value(crate::world_commit::RootKind::Schema, "schema"),
        left: value(crate::world_commit::RootKind::Schema, "schema"),
        right: value(crate::world_commit::RootKind::Schema, "changed-schema"),
    });
    input.roots.push(JoinRootInput {
        kind: crate::world_commit::RootKind::RuntimeProfile,
        base: value(crate::world_commit::RootKind::RuntimeProfile, "runtime"),
        left: value(crate::world_commit::RootKind::RuntimeProfile, "runtime"),
        right: JoinValue {
            available: false,
            ..value(crate::world_commit::RootKind::RuntimeProfile, "runtime")
        },
    });
    input.roots.push(JoinRootInput {
        kind: crate::world_commit::RootKind::Policy,
        base: value(crate::world_commit::RootKind::Policy, "policy"),
        left: value(crate::world_commit::RootKind::Policy, "left-policy"),
        right: JoinValue {
            schema_ref: Some(schema("other-policy-schema")),
            ..value(crate::world_commit::RootKind::Policy, "right-policy")
        },
    });
    input.profile.root_modes.insert(crate::world_commit::RootKind::Schema, JoinMode::IdenticalOnly);
    input
        .profile
        .root_modes
        .insert(crate::world_commit::RootKind::RuntimeProfile, JoinMode::IdenticalOnly);
    input.profile.root_modes.insert(crate::world_commit::RootKind::Policy, JoinMode::IdenticalOnly);

    let report = delta_join_roots(&input).expect("diff report");

    assert!(report.roots.contains(&JoinRootDiff {
        kind: crate::world_commit::RootKind::Artifact,
        class: JoinRootDiffClass::Equal,
    }));
    assert!(report.roots.contains(&JoinRootDiff {
        kind: crate::world_commit::RootKind::DurableState,
        class: JoinRootDiffClass::Changed,
    }));
    assert!(report.roots.contains(&JoinRootDiff {
        kind: crate::world_commit::RootKind::RuntimeProfile,
        class: JoinRootDiffClass::Unavailable,
    }));
    assert!(report.roots.contains(&JoinRootDiff {
        kind: crate::world_commit::RootKind::Policy,
        class: JoinRootDiffClass::Incompatible,
    }));

    input.profile.root_modes.remove(&crate::world_commit::RootKind::Schema);
    let excluded = delta_join_roots(&input).expect("excluded diff");
    assert!(excluded.roots.contains(&JoinRootDiff {
        kind: crate::world_commit::RootKind::Schema,
        class: JoinRootDiffClass::ProfileExcluded,
    }));
}

#[test]
fn absent_and_duplicate_inputs_are_never_reported_as_equal() {
    // r[verify molten.world_merge.diff]
    let mut input = request();
    input.roots[0].base.root = None;
    input.roots[0].left.root = None;
    input.roots[0].right.root = None;
    let report = delta_join_roots(&input).expect("absent diff");
    assert_eq!(report.roots[0].class, JoinRootDiffClass::Absent);

    input.roots.push(input.roots[0].clone());
    assert!(delta_join_roots(&input).expect_err("duplicate root denied").contains(&JoinIssue::DuplicateRoot));
}

#[test]
fn branch_creation_and_deletion_are_classified_as_changes_not_absence() {
    // r[verify molten.world_commit.merge_conservative_precedence_and_full_graph_closure]
    let artifact_schema = || Some(schema("artifact-schema"));
    let classify = |base: JoinValue, left: JoinValue, right: JoinValue| {
        let mut input = request();
        input.roots[0] = JoinRootInput {
            kind: crate::world_commit::RootKind::Artifact,
            base,
            left,
            right,
        };
        delta_join_roots(&input).expect("diff report").roots[0].class
    };
    let present = |label: &str| value(crate::world_commit::RootKind::Artifact, label);

    // One-sided deletion and one-sided creation.
    assert_eq!(
        classify(present("artifact"), absent(artifact_schema()), present("artifact")),
        JoinRootDiffClass::Changed
    );
    assert_eq!(
        classify(absent(artifact_schema()), present("created"), absent(artifact_schema())),
        JoinRootDiffClass::Changed
    );
    // Concurrent creation of different roots, and deletion against update.
    assert_eq!(
        classify(absent(artifact_schema()), present("left-created"), present("right-created")),
        JoinRootDiffClass::Changed
    );
    assert_eq!(
        classify(present("artifact"), absent(artifact_schema()), present("updated")),
        JoinRootDiffClass::Changed
    );
    // Both sides create the same root; a shared deletion is still a change, never equality.
    assert_eq!(
        classify(absent(artifact_schema()), present("created"), present("created")),
        JoinRootDiffClass::Equal
    );
    assert_eq!(
        classify(present("artifact"), absent(artifact_schema()), absent(artifact_schema())),
        JoinRootDiffClass::Changed
    );
    // Created roots with different schemas are incompatible, not absent.
    let other_schema = JoinValue {
        schema_ref: Some(schema("other-artifact-schema")),
        ..present("right-created")
    };
    assert_eq!(
        classify(absent(artifact_schema()), present("left-created"), other_schema),
        JoinRootDiffClass::Incompatible
    );
}
