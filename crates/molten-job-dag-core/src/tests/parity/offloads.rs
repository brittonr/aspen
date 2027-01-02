//! Remote execution closure descriptor, request, receiver closure plans and admission receipts,
//! rebuilt from the base `remote_execution_fixture("parity")` inputs.

use super::*;

fn remote(kind: &str) -> String {
    test_ref(&format!("remote-{kind}-parity"))
}

fn descriptor_value() -> Packed {
    remote_execution_closure_descriptor_value(&RemoteExecutionClosureDescriptorInput {
        root_artifact_ref: remote("root"),
        dependency_refs: vec![remote("root"), remote("dependency")],
        closure_digest_ref: Some(remote("closure-digest")),
        artifact_kind: "stage".to_string(),
        size_bound_ref: remote("size-bound"),
        effect_manifest_ref: remote("effect"),
        handler_profile: "local-echo-v1".to_string(),
        policy_refs: vec![remote("policy")],
        evidence_refs: vec![remote("provenance")],
        replay_nonce_ref: remote("replay-nonce"),
    })
    .expect("remote descriptor")
}

fn request_value(descriptor: &Packed) -> Packed {
    remote_execution_request_value(
        &RemoteExecutionRequestInput {
            execution_id: "remote-execution-parity".to_string(),
            root_artifact_ref: remote("root"),
            closure_descriptor: descriptor.clone(),
            entrypoint_id: "main".to_string(),
            argument: record("argument-ref", vec![string(remote("argument"))]),
            effect_manifest_ref: remote("effect"),
            handler_profile: "local-echo-v1".to_string(),
            capability_refs: vec![remote("capability")],
            policy_refs: vec![remote("policy")],
            provenance_refs: vec![remote("provenance")],
            source_gate_refs: vec![remote("source-gate")],
            resource_refs: vec![remote("resource")],
            reply_route_ref: remote("reply"),
            evidence_refs: vec![remote("source-gate"), remote("resource")],
        },
        &CanonicalOrder,
    )
    .expect("remote request")
}

fn closure_plan(descriptor: &Packed, present: Vec<String>, sender: Vec<String>) -> RemoteExecutionClosurePlan {
    plan_remote_execution_closure(RemoteExecutionClosurePlanInput {
        closure_descriptor: descriptor.clone(),
        receiver_present_refs: present,
        sender_payload_refs: sender,
    })
    .expect("remote closure plan")
}

fn admission(request: &Packed, plan: &Packed, fetched: Vec<String>) -> RemoteExecutionAdmissionReceipt {
    admit_remote_execution(RemoteExecutionAdmissionInput {
        request: request.clone(),
        closure_plan: plan.clone(),
        fetched_refs: fetched.clone(),
        verified_artifact_refs: fetched,
        admitted_capability_refs: vec![remote("capability")],
        handler_profile_admission_ref: remote("handler-admission"),
        local_policy_refs: vec![remote("policy")],
        provenance_receipt_refs: vec![remote("provenance")],
        source_gate_receipt_refs: vec![remote("source-gate")],
        resource_receipt_refs: vec![remote("resource")],
        evidence_refs: vec![remote("provenance"), remote("source-gate")],
    })
    .expect("remote admission")
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn remote_execution_records_match_base() {
    let descriptor = descriptor_value();
    pin(molten_preserves_core::view::FieldLabel("remote.descriptor"), &canonical_hash(&descriptor));
    let request = request_value(&descriptor);
    pin(molten_preserves_core::view::FieldLabel("remote.request"), &canonical_hash(&request));
    let parsed = parse_remote_execution_request(&request).expect("parse remote request");
    pin(molten_preserves_core::view::FieldLabel("remote.request.request_ref"), &parsed.request_ref);
    let missing = closure_plan(&descriptor, vec![remote("root")], vec![remote("dependency")]);
    pin(molten_preserves_core::view::FieldLabel("remote.plan.missing_dep.plan_ref"), &missing.plan_ref);
    let present = closure_plan(&descriptor, vec![remote("root"), remote("dependency")], Vec::new());
    pin(molten_preserves_core::view::FieldLabel("remote.plan.all_present.plan_ref"), &present.plan_ref);
    let extra = closure_plan(&descriptor, Vec::new(), vec![remote("dependency"), remote("extra")]);
    pin(molten_preserves_core::view::FieldLabel("remote.plan.sender_extra.plan_ref"), &extra.plan_ref);
    let pass = admission(&request, &missing.value, vec![remote("dependency")]);
    pin(
        molten_preserves_core::view::FieldLabel(&format!("remote.admission.pass.{}", pass.decision)),
        &pass.receipt_ref,
    );
    let deny = admission(&request, &missing.value, Vec::new());
    pin(
        molten_preserves_core::view::FieldLabel(&format!("remote.admission.unfetched.{}", deny.decision)),
        &deny.receipt_ref,
    );
}
