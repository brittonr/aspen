//! Remote execution closure descriptors, requests, receiver closure plans and admission receipts.
// r[verify molten.job_dag.no_std_job_dag_kernel]

use molten_preserves_core::build::*;

use super::*;
use crate::offload::*;

type Packed = molten_preserves_core::model::PackedValue;

fn test_ref(label: &str) -> String {
    content_ref_from_bytes(label.as_bytes())
}

struct Fixture {
    root: String,
    dependency: String,
    extra: String,
    capability: String,
    policy: String,
    provenance: String,
    descriptor: Packed,
    plan: RemoteExecutionClosurePlan,
}

fn descriptor_input(root: &str, dependencies: Vec<String>) -> RemoteExecutionClosureDescriptorInput {
    RemoteExecutionClosureDescriptorInput {
        root_artifact_ref: root.to_string(),
        dependency_refs: dependencies,
        closure_digest_ref: Some(test_ref("closure-digest")),
        artifact_kind: "stage".to_string(),
        size_bound_ref: test_ref("size-bound"),
        effect_manifest_ref: test_ref("effect"),
        handler_profile: "local-echo-v1".to_string(),
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("provenance")],
        replay_nonce_ref: test_ref("replay-nonce"),
    }
}

fn fixture() -> Fixture {
    let (root, dependency) = (test_ref("root"), test_ref("dependency"));
    let input = descriptor_input(&root, vec![root.clone(), dependency.clone()]);
    let descriptor = remote_execution_closure_descriptor_value(&input).expect("descriptor");
    let plan = plan_remote_execution_closure(RemoteExecutionClosurePlanInput {
        closure_descriptor: descriptor.clone(),
        receiver_present_refs: vec![root.clone()],
        sender_payload_refs: vec![dependency.clone()],
    })
    .expect("plan");
    assert_eq!(plan.root_artifact_ref, root);
    assert_eq!(plan.missing_refs, vec![dependency.clone()]);
    Fixture {
        root,
        dependency,
        extra: test_ref("extra"),
        capability: test_ref("capability"),
        policy: test_ref("policy"),
        provenance: test_ref("provenance"),
        descriptor,
        plan,
    }
}

fn request_input(fixture: &Fixture) -> RemoteExecutionRequestInput {
    RemoteExecutionRequestInput {
        execution_id: "remote-execution".to_string(),
        root_artifact_ref: fixture.root.clone(),
        closure_descriptor: fixture.descriptor.clone(),
        entrypoint_id: "main".to_string(),
        argument: record("argument-ref", vec![string(test_ref("argument"))]),
        effect_manifest_ref: test_ref("effect"),
        handler_profile: "local-echo-v1".to_string(),
        capability_refs: vec![fixture.capability.clone()],
        policy_refs: vec![fixture.policy.clone()],
        provenance_refs: vec![fixture.provenance.clone()],
        source_gate_refs: vec![test_ref("source-gate")],
        resource_refs: vec![test_ref("resource")],
        reply_route_ref: test_ref("reply"),
        evidence_refs: vec![test_ref("source-gate"), test_ref("resource")],
    }
}

fn admission_input(fixture: &Fixture) -> RemoteExecutionAdmissionInput {
    RemoteExecutionAdmissionInput {
        request: remote_execution_request_value(&request_input(fixture), &CanonicalOrder).expect("request"),
        closure_plan: fixture.plan.value.clone(),
        fetched_refs: vec![fixture.dependency.clone()],
        verified_artifact_refs: vec![fixture.dependency.clone()],
        admitted_capability_refs: vec![fixture.capability.clone()],
        handler_profile_admission_ref: test_ref("handler-admission"),
        local_policy_refs: vec![fixture.policy.clone()],
        provenance_receipt_refs: vec![fixture.provenance.clone()],
        source_gate_receipt_refs: vec![test_ref("source-gate")],
        resource_receipt_refs: vec![test_ref("resource")],
        evidence_refs: vec![fixture.provenance.clone(), test_ref("source-gate")],
    }
}

fn diagnostics_of(input: RemoteExecutionAdmissionInput) -> Vec<String> {
    let receipt = admit_remote_execution(input).expect("admission receipt");
    assert_eq!(receipt.decision, if receipt.diagnostics.is_empty() { "pass" } else { "deny" });
    receipt.diagnostics
}

#[test]
fn plan_partitions_present_missing_and_sender_extra_refs() {
    let fixture = fixture();
    let second = test_ref("second-dependency");
    let descriptor = remote_execution_closure_descriptor_value(&descriptor_input(&fixture.root, vec![
        fixture.root.clone(),
        fixture.dependency.clone(),
        second.clone(),
    ]))
    .expect("descriptor");
    let plan = plan_remote_execution_closure(RemoteExecutionClosurePlanInput {
        closure_descriptor: descriptor,
        receiver_present_refs: vec![fixture.root.clone(), fixture.root.clone()],
        sender_payload_refs: vec![fixture.dependency.clone(), fixture.extra.clone()],
    })
    .expect("plan");
    let mut missing = vec![fixture.dependency.clone(), second];
    missing.sort();
    assert_eq!(plan.already_present_refs, vec![fixture.root.clone()]);
    assert_eq!(plan.missing_refs, missing);
    assert_eq!(plan.selected_fetch_refs, missing);
    assert_eq!(plan.sender_extra_refs, vec![fixture.extra.clone()]);
    assert_eq!(plan.diagnostics, vec![format!(
        "sender pushed unrequested remote execution ref {}",
        fixture.extra
    )]);
    assert!(fixture.plan.sender_extra_refs.is_empty());
}

#[test]
fn admission_passes_complete_verified_closure() {
    let fixture = fixture();
    let receipt = admit_remote_execution(admission_input(&fixture)).expect("admission");
    assert_eq!(receipt.decision, "pass", "{:?}", receipt.diagnostics);
    assert_eq!(receipt.root_artifact_ref, fixture.root);
    assert_eq!(receipt.closure_plan_ref, fixture.plan.plan_ref);
    assert_eq!(receipt.fetched_refs, vec![fixture.dependency.clone()]);
    assert_eq!(parse_remote_execution_admission_receipt(&receipt.value).expect("parse receipt"), receipt);
}

#[test]
fn admission_denies_missing_unselected_and_unverified_fetches() {
    let fixture = fixture();
    let missing = RemoteExecutionAdmissionInput {
        fetched_refs: Vec::new(),
        ..admission_input(&fixture)
    };
    assert_eq!(diagnostics_of(missing), vec![format!(
        "remote execution missing dependency was not fetched: {}",
        fixture.dependency
    )]);
    let unselected = RemoteExecutionAdmissionInput {
        fetched_refs: vec![fixture.dependency.clone(), fixture.extra.clone()],
        verified_artifact_refs: vec![fixture.dependency.clone(), fixture.extra.clone()],
        ..admission_input(&fixture)
    };
    assert_eq!(diagnostics_of(unselected), vec![format!(
        "remote execution fetched ref was not receiver-selected: {}",
        fixture.extra
    )]);
    let unverified = RemoteExecutionAdmissionInput {
        verified_artifact_refs: Vec::new(),
        ..admission_input(&fixture)
    };
    assert_eq!(diagnostics_of(unverified), vec![format!(
        "remote execution fetched ref lacks hash verification: {}",
        fixture.dependency
    )]);
}

#[test]
fn admission_denies_missing_capability_and_local_policy() {
    let fixture = fixture();
    let denied = RemoteExecutionAdmissionInput {
        admitted_capability_refs: Vec::new(),
        local_policy_refs: Vec::new(),
        ..admission_input(&fixture)
    };
    assert_eq!(diagnostics_of(denied), vec![
        format!("remote execution missing admitted capability: {}", fixture.capability),
        format!("remote execution local policy did not admit policy ref: {}", fixture.policy),
    ]);
}

#[test]
fn admission_denies_missing_provenance_source_gate_and_resource_evidence() {
    let fixture = fixture();
    let denied = RemoteExecutionAdmissionInput {
        provenance_receipt_refs: Vec::new(),
        source_gate_receipt_refs: Vec::new(),
        resource_receipt_refs: Vec::new(),
        ..admission_input(&fixture)
    };
    assert_eq!(diagnostics_of(denied), vec![
        "remote execution missing provenance admission evidence".to_string(),
        "remote execution missing source-gate evidence".to_string(),
        "remote execution missing resource admission evidence".to_string(),
    ]);
    let unbound = RemoteExecutionAdmissionInput {
        handler_profile_admission_ref: String::new(),
        ..admission_input(&fixture)
    };
    let error = admit_remote_execution(unbound).expect_err("empty handler profile admission ref");
    assert_eq!(error.to_string(), "remote execution handler profile admission ref cannot be empty");
}

#[test]
fn admission_denies_plan_for_another_root() {
    let fixture = fixture();
    let other_root = test_ref("other-root");
    let other = remote_execution_closure_descriptor_value(&descriptor_input(&other_root, vec![other_root.clone()]))
        .expect("other descriptor");
    let other_plan = plan_remote_execution_closure(RemoteExecutionClosurePlanInput {
        closure_descriptor: other,
        receiver_present_refs: vec![other_root],
        sender_payload_refs: Vec::new(),
    })
    .expect("other plan");
    let denied = RemoteExecutionAdmissionInput {
        closure_plan: other_plan.value,
        ..admission_input(&fixture)
    };
    let first = diagnostics_of(denied).into_iter().next();
    assert_eq!(first.as_deref(), Some("remote execution closure plan root does not match request"));
}

#[test]
fn descriptor_builder_refuses_missing_root_dependency() {
    let fixture = fixture();
    let error = remote_execution_closure_descriptor_value(&descriptor_input(&fixture.root, vec![fixture.dependency]))
        .expect_err("root must be a dependency");
    assert_eq!(error.to_string(), "remote execution closure descriptor must include the root artifact ref");
}

#[test]
fn request_builder_refuses_mismatches_and_ambient_argument() {
    let fixture = fixture();
    let refusal = |input: RemoteExecutionRequestInput| {
        remote_execution_request_value(&input, &CanonicalOrder).expect_err("refused").to_string()
    };
    let root = RemoteExecutionRequestInput {
        root_artifact_ref: fixture.extra.clone(),
        ..request_input(&fixture)
    };
    assert_eq!(refusal(root), "remote execution request root does not match closure descriptor");
    let effect = RemoteExecutionRequestInput {
        effect_manifest_ref: fixture.extra.clone(),
        ..request_input(&fixture)
    };
    assert_eq!(refusal(effect), "remote execution request effect manifest does not match closure descriptor");
    let handler = RemoteExecutionRequestInput {
        handler_profile: "wrong-profile".to_string(),
        ..request_input(&fixture)
    };
    assert_eq!(refusal(handler), "remote execution request handler profile does not match closure descriptor");
    let mobile = RemoteExecutionRequestInput {
        argument: record("raw-closure", vec![string("heap")]),
        ..request_input(&fixture)
    };
    assert!(refusal(mobile).starts_with("job stage config contains mobile/ambient token"));
}

#[test]
fn parsers_round_trip_builder_output() {
    let fixture = fixture();
    let descriptor = parse_remote_execution_closure_descriptor(&fixture.descriptor).expect("parse descriptor");
    assert_eq!(descriptor.descriptor_ref, canonical_hash(&fixture.descriptor));
    assert_eq!(descriptor.evidence_refs.last(), Some(&descriptor.replay_nonce_ref));
    let rebuilt = remote_execution_closure_descriptor_value(&RemoteExecutionClosureDescriptorInput {
        root_artifact_ref: descriptor.root_artifact_ref.clone(),
        dependency_refs: descriptor.dependency_refs.clone(),
        closure_digest_ref: descriptor.closure_digest_ref.clone(),
        artifact_kind: descriptor.artifact_kind.clone(),
        size_bound_ref: descriptor.size_bound_ref.clone(),
        effect_manifest_ref: descriptor.effect_manifest_ref.clone(),
        handler_profile: descriptor.handler_profile.clone(),
        policy_refs: descriptor.policy_refs.clone(),
        evidence_refs: descriptor.evidence_refs.clone(),
        replay_nonce_ref: descriptor.replay_nonce_ref.clone(),
    })
    .expect("rebuilt descriptor");
    assert_eq!(rebuilt, fixture.descriptor);

    let input = request_input(&fixture);
    let request_value = remote_execution_request_value(&input, &CanonicalOrder).expect("request");
    let request = parse_remote_execution_request(&request_value).expect("parse request");
    assert_eq!(request.closure_descriptor, descriptor);
    assert_eq!(request.argument, input.argument);
    assert_eq!(request.value, request_value);
    assert_eq!(request.clone().map_values(&mut |value| Ok::<_, ()>(value)), Ok(request));

    assert_eq!(parse_remote_execution_closure_plan(&fixture.plan.value).expect("parse plan"), fixture.plan);
    let error = parse_remote_execution_request(&fixture.plan.value).expect_err("plan is not a request");
    assert_eq!(error.to_string(), "expected <remote-execution-request-v1 ...> with arity 16");
}
