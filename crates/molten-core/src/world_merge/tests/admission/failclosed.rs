//! Runtime-sensitive, unavailable, undeclared and schema-mismatched merge inputs fail closed.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn runtime_sensitive_ambiguous_duplicate_and_bounded_inputs_fail_closed() {
    // r[verify molten.world_merge.verification]
    let mut runtime = request();
    runtime
        .profile
        .root_modes
        .insert(crate::world_commit::RootKind::Tasks, JoinMode::AncestorReplacement);
    runtime.roots.push(JoinRootInput {
        kind: crate::world_commit::RootKind::Tasks,
        base: value(crate::world_commit::RootKind::Tasks, "tasks-base"),
        left: value(crate::world_commit::RootKind::Tasks, "tasks-left"),
        right: value(crate::world_commit::RootKind::Tasks, "tasks-right"),
    });
    assert!(
        plan_join(runtime, Vec::new(), None)
            .expect_err("task merge denied")
            .contains(&JoinIssue::RuntimeSensitiveRoot(crate::world_commit::RootKind::Tasks))
    );

    let mut ambiguous = request();
    ambiguous.common_ancestor_ambiguous = true;
    assert!(
        plan_join(ambiguous, Vec::new(), None)
            .expect_err("ambiguous base denied")
            .contains(&JoinIssue::AmbiguousBase)
    );

    let mut duplicate = request();
    duplicate.source_heads.push(duplicate.source_heads[0].clone());
    assert!(
        plan_join(duplicate, Vec::new(), None)
            .expect_err("duplicate source denied")
            .contains(&JoinIssue::DuplicateSource)
    );

    let mut bounded = request();
    bounded.bounds.max_roots = 1;
    assert!(
        plan_join(bounded, Vec::new(), None)
            .expect_err("root bound denied")
            .contains(&JoinIssue::RootLimitExceeded)
    );
}

fn join_issues(input: JoinRequest, handler: Option<&dyn WorldMergeHandler>) -> Vec<JoinIssue> {
    plan_join(input, Vec::new(), handler).expect_err("merge denied")
}

#[test]
fn equal_roots_do_not_bypass_runtime_sensitivity_availability_or_profile_modes() {
    // r[verify molten.world_commit.merge_conservative_precedence_and_full_graph_closure]
    for kind in [
        crate::world_commit::RootKind::Tasks,
        crate::world_commit::RootKind::Entropy,
    ] {
        let mut runtime = request();
        runtime.profile.root_modes.insert(kind, JoinMode::IdenticalOnly);
        runtime.roots.push(JoinRootInput {
            kind,
            base: value(kind, "runtime-base"),
            left: value(kind, "runtime-equal"),
            right: value(kind, "runtime-equal"),
        });
        assert!(join_issues(runtime, None).contains(&JoinIssue::RuntimeSensitiveRoot(kind)));
    }

    let mut excluded = request();
    excluded.roots.push(JoinRootInput {
        kind: crate::world_commit::RootKind::Policy,
        base: value(crate::world_commit::RootKind::Policy, "policy"),
        left: value(crate::world_commit::RootKind::Policy, "policy"),
        right: value(crate::world_commit::RootKind::Policy, "policy"),
    });
    assert!(!excluded.profile.root_modes.contains_key(&crate::world_commit::RootKind::Policy));
    assert!(
        join_issues(excluded.clone(), None)
            .contains(&JoinIssue::ModeNotDeclared(crate::world_commit::RootKind::Policy))
    );

    let mut unavailable = request();
    unavailable.roots[0].right.available = false;
    assert_eq!(unavailable.roots[0].left.root, unavailable.roots[0].right.root);
    assert!(
        join_issues(unavailable, None).contains(&JoinIssue::UnavailableRoot(crate::world_commit::RootKind::Artifact))
    );

    excluded.profile.root_modes.insert(crate::world_commit::RootKind::Policy, JoinMode::IdenticalOnly);
    let admitted = plan_join(excluded, Vec::new(), None).expect("declared equal root merges");
    assert!(admitted.outputs.iter().any(|output| {
        output.kind == crate::world_commit::RootKind::Policy
            && matches!(&output.output, JoinOutput::Selected(selected) if selected == &root(crate::world_commit::RootKind::Policy, "policy"))
    }));
}

#[test]
fn application_handler_enforces_declared_input_schema() {
    // r[verify molten.world_commit.merge_conservative_precedence_and_full_graph_closure]
    let mut input = request();
    let handler_profile = JoinApplicationHandlerProfile {
        handler_ref: WorldMergeHandlerRef::new(reference("handler")).expect("handler ref"),
        behavior_ref: WorldMergeHandlerRef::new(reference("handler-behavior")).expect("behavior ref"),
        input_schema: schema("declared-handler-input"),
        output_schema: schema("schema-output"),
        policy_ref: input.profile.policy_ref.clone(),
        max_output_bytes: input.bounds.max_value_bytes,
        pure: true,
    };
    input.profile.root_modes.insert(crate::world_commit::RootKind::Schema, JoinMode::ApplicationHandler);
    input.profile.handlers.insert(crate::world_commit::RootKind::Schema, handler_profile.clone());
    let declared = |label: &str| JoinValue {
        schema_ref: Some(schema("declared-handler-input")),
        ..value(crate::world_commit::RootKind::Schema, label)
    };
    let handler = TestHandler {
        profile: handler_profile,
        requested_effect: false,
    };

    let mut matching = input.clone();
    matching.roots.push(JoinRootInput {
        kind: crate::world_commit::RootKind::Schema,
        base: declared("base"),
        left: declared("left"),
        right: declared("right"),
    });
    plan_join(matching, Vec::new(), Some(&handler)).expect("declared input schema merges");

    // Base, left, and right agree with each other but not with the handler's declared input.
    let mut mismatched = input.clone();
    mismatched.roots.push(JoinRootInput {
        kind: crate::world_commit::RootKind::Schema,
        base: value(crate::world_commit::RootKind::Schema, "base"),
        left: value(crate::world_commit::RootKind::Schema, "left"),
        right: value(crate::world_commit::RootKind::Schema, "right"),
    });
    assert!(
        join_issues(mismatched, Some(&handler))
            .contains(&JoinIssue::HandlerInputSchemaMismatch(crate::world_commit::RootKind::Schema))
    );

    // The equal-root path of a handler-mode root is held to the same declared input schema.
    let mut equal_mismatched = input;
    equal_mismatched.roots.push(JoinRootInput {
        kind: crate::world_commit::RootKind::Schema,
        base: value(crate::world_commit::RootKind::Schema, "base"),
        left: value(crate::world_commit::RootKind::Schema, "same"),
        right: value(crate::world_commit::RootKind::Schema, "same"),
    });
    assert!(
        join_issues(equal_mismatched, Some(&handler))
            .contains(&JoinIssue::HandlerInputSchemaMismatch(crate::world_commit::RootKind::Schema))
    );
}
