use super::super::*;
use super::support::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod failclosed;

const EXPECTED_OUTPUT_ROOTS: usize = 2;

struct TestHandler {
    profile: WorldApplicationHandlerProfile,
    requested_effect: bool,
}

impl WorldMergeHandler for TestHandler {
    fn profile(&self) -> &WorldApplicationHandlerProfile {
        &self.profile
    }

    fn merge(&self, input: &WorldApplicationMergeInput<'_>) -> Result<WorldApplicationMergeOutput, &'static str> {
        let mut output = input.left.to_vec();
        output.extend_from_slice(input.right);
        Ok(WorldApplicationMergeOutput {
            canonical_bytes: output,
            requested_effect: self.requested_effect,
        })
    }
}

#[test]
fn ancestor_replacement_and_stable_plan_identity_preserve_all_sources() {
    // r[verify molten.world_merge.admission]
    let input = request();
    let first = plan_world_merge(input.clone(), Vec::new(), None).expect("merge plan");
    let second = plan_world_merge(input, Vec::new(), None).expect("stable merge plan");

    assert_eq!(first, second);
    assert_eq!(first.outputs.len(), EXPECTED_OUTPUT_ROOTS);
    assert!(first.conflicts.is_empty());
    assert_eq!(first.source_heads.len(), EXPECTED_OUTPUT_ROOTS);
    assert!(first.plan_ref.as_str().starts_with("blake3:"));
    let durable = first
        .outputs
        .iter()
        .find(|output| output.kind == crate::world_commit::RootKind::DurableState)
        .expect("durable output");
    assert!(matches!(
        &durable.output,
        WorldMergeOutput::Selected(selected) if selected == &root(crate::world_commit::RootKind::DurableState, "left-state")
    ));
}

#[test]
fn keyed_values_merge_disjoint_changes_and_preserve_concurrent_conflicts() {
    // r[verify molten.world_merge.handlers]
    let mut input = request();
    input
        .profile
        .root_modes
        .insert(crate::world_commit::RootKind::DurableState, WorldMergeMode::KeyedDurableValues);
    {
        let durable = input
            .roots
            .iter_mut()
            .find(|root| root.kind == crate::world_commit::RootKind::DurableState)
            .expect("durable input");
        durable.base = keyed("base", &[("a", "base-a"), ("b", "base-b")]);
        durable.left = keyed("left", &[("a", "left-a"), ("b", "base-b")]);
        durable.right = keyed("right", &[("a", "base-a"), ("b", "right-b")]);
    }
    let merged = plan_world_merge(input.clone(), Vec::new(), None).expect("disjoint keyed merge");
    let output = merged
        .outputs
        .iter()
        .find(|output| output.kind == crate::world_commit::RootKind::DurableState)
        .expect("generated durable output");
    let WorldMergeOutput::Generated(generated) = &output.output else {
        panic!("keyed durable output is generated data");
    };
    assert_eq!(generated.values["a"], b"left-a");
    assert_eq!(generated.values["b"], b"right-b");

    input
        .roots
        .iter_mut()
        .find(|root| root.kind == crate::world_commit::RootKind::DurableState)
        .expect("durable input")
        .right = keyed("right", &[("a", "right-a"), ("b", "base-b")]);
    let conflicted = plan_world_merge(input, Vec::new(), None).expect("conflict plan");
    assert!(conflicted.conflicts.iter().any(|conflict| conflict.key.as_deref() == Some("a")));
    assert!(!conflicted.outputs.iter().any(|output| output.kind == crate::world_commit::RootKind::DurableState));
}

#[test]
fn pure_application_handler_is_exact_and_effect_requests_are_denied() {
    // r[verify molten.world_merge.handlers]
    let mut input = request();
    let handler_profile = WorldApplicationHandlerProfile {
        handler_ref: WorldMergeHandlerRef::new(reference("handler")).expect("handler ref"),
        behavior_ref: WorldMergeHandlerRef::new(reference("handler-behavior")).expect("behavior ref"),
        input_schema: schema("schema-schema"),
        output_schema: schema("schema-output"),
        policy_ref: input.profile.policy_ref.clone(),
        max_output_bytes: input.bounds.max_value_bytes,
        pure: true,
    };
    input
        .profile
        .root_modes
        .insert(crate::world_commit::RootKind::Schema, WorldMergeMode::ApplicationHandler);
    input.profile.handlers.insert(crate::world_commit::RootKind::Schema, handler_profile.clone());
    input.roots.push(WorldMergeRootInput {
        kind: crate::world_commit::RootKind::Schema,
        base: value(crate::world_commit::RootKind::Schema, "base"),
        left: value(crate::world_commit::RootKind::Schema, "left"),
        right: value(crate::world_commit::RootKind::Schema, "right"),
    });
    let handler = TestHandler {
        profile: handler_profile.clone(),
        requested_effect: false,
    };
    let plan = plan_world_merge(input.clone(), Vec::new(), Some(&handler)).expect("application merge");
    assert!(plan.outputs.iter().any(|output| {
        output.kind == crate::world_commit::RootKind::Schema
            && matches!(&output.output, WorldMergeOutput::Generated(generated) if generated.bytes.is_some())
    }));

    let effectful = TestHandler {
        profile: handler_profile,
        requested_effect: true,
    };
    assert!(
        plan_world_merge(input, Vec::new(), Some(&effectful))
            .expect_err("effectful handler denied")
            .contains(&WorldMergeIssue::HandlerEffectRequested(crate::world_commit::RootKind::Schema))
    );
}

#[test]
fn absent_outputs_are_admitted_only_under_present_root_profiles() {
    // r[verify molten.audit_f13.output_kind]
    // r[verify molten.audit_f13.absence]
    let mut absent_request = request();
    {
        let artifact = absent_request
            .roots
            .iter_mut()
            .find(|root| root.kind == crate::world_commit::RootKind::Artifact)
            .expect("artifact");
        artifact.base = absent(Some(schema("artifact-schema")));
        artifact.left = absent(Some(schema("artifact-schema")));
        artifact.right = absent(Some(schema("artifact-schema")));
    }
    let plan = plan_world_merge(absent_request.clone(), Vec::new(), None).expect("absent artifact output");
    let artifact = plan
        .outputs
        .iter()
        .find(|output| output.kind == crate::world_commit::RootKind::Artifact)
        .expect("artifact output");
    assert_eq!(artifact.output, WorldMergeOutput::Absent);

    let mut incompatible = absent_request.clone();
    incompatible.roots[0].right = absent(None);
    assert!(
        plan_world_merge(incompatible, Vec::new(), None)
            .expect_err("incompatible absent metadata denied")
            .contains(&WorldMergeIssue::IncompatibleSchema(crate::world_commit::RootKind::Artifact))
    );

    let mut content_mode = absent_request.clone();
    content_mode
        .profile
        .root_modes
        .insert(crate::world_commit::RootKind::Artifact, WorldMergeMode::KeyedDurableValues);
    assert!(
        plan_world_merge(content_mode, Vec::new(), None)
            .expect_err("content-producing profile requires a present root")
            .contains(&WorldMergeIssue::UnsupportedAbsence(crate::world_commit::RootKind::Artifact))
    );

    let mut undeclared = absent_request.clone();
    undeclared.roots[0].kind = crate::world_commit::RootKind::Policy;
    assert!(
        plan_world_merge(undeclared, Vec::new(), None)
            .expect_err("undeclared kind cannot be absent")
            .contains(&WorldMergeIssue::ModeNotDeclared(crate::world_commit::RootKind::Policy))
    );

    let mut runtime = absent_request;
    runtime.roots[0].kind = crate::world_commit::RootKind::Tasks;
    runtime
        .profile
        .root_modes
        .insert(crate::world_commit::RootKind::Tasks, WorldMergeMode::AncestorReplacement);
    assert!(
        plan_world_merge(runtime, Vec::new(), None)
            .expect_err("runtime-sensitive absence denied")
            .contains(&WorldMergeIssue::RuntimeSensitiveRoot(crate::world_commit::RootKind::Tasks))
    );
}

#[test]
fn absent_and_generated_empty_outputs_have_distinct_plan_identities() {
    // r[verify molten.audit_f13.compatibility]
    let mut input = request();
    input
        .profile
        .root_modes
        .insert(crate::world_commit::RootKind::DurableState, WorldMergeMode::KeyedDurableValues);
    {
        let durable = input
            .roots
            .iter_mut()
            .find(|root| root.kind == crate::world_commit::RootKind::DurableState)
            .expect("durable");
        durable.base = keyed("base", &[]);
        durable.left = keyed("left", &[]);
        durable.right = keyed("right", &[]);
    }
    let mut generated = plan_world_merge(input, Vec::new(), None).expect("generated empty plan");
    let is_empty_generated = generated
        .outputs
        .iter()
        .find(|output| output.kind == crate::world_commit::RootKind::DurableState)
        .is_some_and(|output| {
            matches!(&output.output, WorldMergeOutput::Generated(output) if output.values.is_empty() && output.bytes.is_none())
        });
    assert!(is_empty_generated, "keyed empty result is generated data");
    assert!(validate_world_merge_plan(&generated).is_ok());

    let generated_output = generated
        .outputs
        .iter_mut()
        .find(|output| output.kind == crate::world_commit::RootKind::DurableState)
        .expect("generated output");
    generated_output.output = WorldMergeOutput::Absent;
    assert_eq!(
        validate_world_merge_plan(&generated).expect_err("absence cannot reuse generated identity"),
        WorldMergeIssue::PlanIdentityMismatch
    );
}
