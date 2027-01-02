//! Remote execution requests: an entrypoint and canonical argument bound to a closure descriptor,
//! with the capability, policy, provenance, source-gate and resource refs the receiver must admit.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const REQUEST_ARITY: u64 = REMOTE_EXECUTION_REQUEST_FIELDS + 1;

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn remote_execution_request_value(
    input: &RemoteExecutionRequestInput,
    order: &impl crate::graph::AmbientTokenOrder,
) -> Result<PackedValue> {
    validate_non_empty(&input.execution_id, molten_preserves_core::view::FieldLabel("remote execution id"))?;
    validate_ref(
        &input.root_artifact_ref,
        molten_preserves_core::view::FieldLabel("remote execution request root artifact ref"),
    )?;
    let closure = parse_remote_execution_closure_descriptor(&input.closure_descriptor)?;
    if closure.root_artifact_ref != input.root_artifact_ref {
        return Err(WorkflowError::rejected("remote execution request root does not match closure descriptor"));
    }
    validate_non_empty(&input.entrypoint_id, molten_preserves_core::view::FieldLabel("remote execution entrypoint"))?;
    reject_mobile_closure_config(&input.argument, order)?;
    validate_ref(
        &input.effect_manifest_ref,
        molten_preserves_core::view::FieldLabel("remote execution effect manifest ref"),
    )?;
    if input.effect_manifest_ref != closure.effect_manifest_ref {
        return Err(WorkflowError::rejected(
            "remote execution request effect manifest does not match closure descriptor",
        ));
    }
    validate_non_empty(
        &input.handler_profile,
        molten_preserves_core::view::FieldLabel("remote execution handler profile"),
    )?;
    if input.handler_profile != closure.handler_profile {
        return Err(WorkflowError::rejected(
            "remote execution request handler profile does not match closure descriptor",
        ));
    }
    validate_request_binding_refs(input)?;
    debug_assert_eq!(closure.root_artifact_ref, input.root_artifact_ref);
    debug_assert_eq!(input.handler_profile, closure.handler_profile);
    Ok(record("remote-execution-request-v1", vec![
        string(REMOTE_EXECUTION_REQUEST_SCHEMA),
        record("execution", vec![string(&input.execution_id)]),
        record("root", vec![string(&input.root_artifact_ref)]),
        record("closure", vec![input.closure_descriptor.clone()]),
        record("entrypoint", vec![string(&input.entrypoint_id)]),
        record("argument", vec![input.argument.clone()]),
        record("effect-manifest", vec![string(&input.effect_manifest_ref)]),
        record("handler-profile", vec![string(&input.handler_profile)]),
        record("capabilities", vec![sorted_refs_value(&input.capability_refs)]),
        record("policy", vec![sorted_refs_value(&input.policy_refs)]),
        record("provenance", vec![sorted_refs_value(&input.provenance_refs)]),
        record("source-gate", vec![sorted_refs_value(&input.source_gate_refs)]),
        record("resource", vec![sorted_refs_value(&input.resource_refs)]),
        record("reply-route", vec![string(&input.reply_route_ref)]),
        record("evidence", vec![sorted_refs_value(&input.evidence_refs)]),
        passing_checks(&[
            "exact-artifact-ref",
            "closure-descriptor-bound",
            "canonical-argument-or-ref",
            "handler-profile-bound",
            "receiver-policy-required",
            "no-mobile-closure-authority",
        ]),
    ]))
}

pub fn parse_remote_execution_request(value: &PackedValue) -> Result<RemoteExecutionRequest> {
    let fields = simple_record_fields(value, "remote-execution-request-v1", REQUEST_ARITY)?;
    require_schema(
        &fields[0],
        REMOTE_EXECUTION_REQUEST_SCHEMA,
        molten_preserves_core::view::FieldLabel("remote execution request schema"),
    )?;
    let checks = parse_checks(&fields[15])?;
    require_check(&checks, "exact-artifact-ref", molten_preserves_core::view::FieldLabel("remote execution request"))?;
    let closure_value = record_inner(&fields[3], "closure")?;
    let closure_descriptor = parse_remote_execution_closure_descriptor(&closure_value)?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(REQUEST_ARITY));
    debug_assert!(!closure_descriptor.root_artifact_ref.is_empty());
    Ok(RemoteExecutionRequest {
        request_ref: canonical_hash(value),
        execution_id: record_string(&fields[1], "execution")?,
        root_artifact_ref: record_ref(&fields[2], "root")?,
        closure_descriptor,
        entrypoint_id: record_string(&fields[4], "entrypoint")?,
        argument: record_inner(&fields[5], "argument")?,
        effect_manifest_ref: record_ref(&fields[6], "effect-manifest")?,
        handler_profile: record_string(&fields[7], "handler-profile")?,
        capability_refs: record_ref_sequence(&fields[8], "capabilities")?,
        policy_refs: record_ref_sequence(&fields[9], "policy")?,
        provenance_refs: record_ref_sequence(&fields[10], "provenance")?,
        source_gate_refs: record_ref_sequence(&fields[11], "source-gate")?,
        resource_refs: record_ref_sequence(&fields[12], "resource")?,
        reply_route_ref: record_ref(&fields[13], "reply-route")?,
        evidence_refs: record_ref_sequence(&fields[14], "evidence")?,
        value: value.clone(),
    })
}

/// The request's capability, policy, provenance, source-gate, resource, reply-route and evidence
/// refs, checked in the order the old shell checked them.
fn validate_request_binding_refs(input: &RemoteExecutionRequestInput) -> Result<()> {
    validate_refs(&input.capability_refs, "remote execution capability ref")?;
    validate_refs(&input.policy_refs, "remote execution policy ref")?;
    validate_refs(&input.provenance_refs, "remote execution provenance ref")?;
    validate_refs(&input.source_gate_refs, "remote execution source gate ref")?;
    validate_refs(&input.resource_refs, "remote execution resource ref")?;
    validate_ref(&input.reply_route_ref, molten_preserves_core::view::FieldLabel("remote execution reply route ref"))?;
    validate_refs(&input.evidence_refs, "remote execution evidence ref")
}
