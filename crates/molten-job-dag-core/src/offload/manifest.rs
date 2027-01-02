//! Remote execution closure descriptors: the exact root artifact, its dependency closure, and the
//! effect manifest and handler profile the receiver binds it to.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const DESCRIPTOR_ARITY: u64 = REMOTE_EXECUTION_CLOSURE_DESCRIPTOR_FIELDS + 1;

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn remote_execution_closure_descriptor_value(input: &RemoteExecutionClosureDescriptorInput) -> Result<PackedValue> {
    validate_ref(
        &input.root_artifact_ref,
        molten_preserves_core::view::FieldLabel("remote execution root artifact ref"),
    )?;
    validate_refs(&input.dependency_refs, "remote execution dependency ref")?;
    if !input.dependency_refs.contains(&input.root_artifact_ref) {
        return Err(WorkflowError::rejected("remote execution closure descriptor must include the root artifact ref"));
    }
    if let Some(closure_digest_ref) = input.closure_digest_ref.as_deref() {
        validate_ref(
            closure_digest_ref,
            molten_preserves_core::view::FieldLabel("remote execution closure digest ref"),
        )?;
    }
    validate_non_empty(
        &input.artifact_kind,
        molten_preserves_core::view::FieldLabel("remote execution artifact kind"),
    )?;
    validate_ref(&input.size_bound_ref, molten_preserves_core::view::FieldLabel("remote execution size bound ref"))?;
    validate_ref(
        &input.effect_manifest_ref,
        molten_preserves_core::view::FieldLabel("remote execution effect manifest ref"),
    )?;
    validate_non_empty(
        &input.handler_profile,
        molten_preserves_core::view::FieldLabel("remote execution handler profile"),
    )?;
    validate_refs(&input.policy_refs, "remote execution policy ref")?;
    validate_refs(&input.evidence_refs, "remote execution evidence ref")?;
    validate_ref(
        &input.replay_nonce_ref,
        molten_preserves_core::view::FieldLabel("remote execution replay nonce ref"),
    )?;
    let evidence_refs = refs_with_required(&input.evidence_refs, &input.replay_nonce_ref)?;
    debug_assert!(input.dependency_refs.contains(&input.root_artifact_ref));
    debug_assert!(!evidence_refs.is_empty());
    Ok(record("remote-execution-closure-descriptor-v1", vec![
        string(REMOTE_EXECUTION_CLOSURE_DESCRIPTOR_SCHEMA),
        record("root", vec![string(&input.root_artifact_ref)]),
        record("dependencies", vec![sorted_refs_value(&input.dependency_refs)]),
        record("closure-digest", vec![optional_ref_value(input.closure_digest_ref.as_deref())]),
        record("artifact-kind", vec![string(&input.artifact_kind)]),
        record("size-bound", vec![string(&input.size_bound_ref)]),
        record("effect-manifest", vec![string(&input.effect_manifest_ref)]),
        record("handler-profile", vec![string(&input.handler_profile)]),
        record("policy", vec![sorted_refs_value(&input.policy_refs)]),
        record("evidence", vec![sorted_refs_value(&evidence_refs)]),
        passing_checks(&[
            "exact-root-ref",
            "receiver-computes-missing-set",
            "effect-handler-profile-bound",
            "no-mobile-closure-authority",
        ]),
    ]))
}

pub fn parse_remote_execution_closure_descriptor(value: &PackedValue) -> Result<RemoteExecutionClosureDescriptor> {
    let fields = simple_record_fields(value, "remote-execution-closure-descriptor-v1", DESCRIPTOR_ARITY)?;
    require_schema(
        &fields[0],
        REMOTE_EXECUTION_CLOSURE_DESCRIPTOR_SCHEMA,
        molten_preserves_core::view::FieldLabel("remote execution closure descriptor schema"),
    )?;
    let checks = parse_checks(&fields[10])?;
    require_check(
        &checks,
        "exact-root-ref",
        molten_preserves_core::view::FieldLabel("remote execution closure descriptor"),
    )?;
    let root_artifact_ref = record_ref(&fields[1], "root")?;
    let dependency_refs = record_ref_sequence(&fields[2], "dependencies")?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(DESCRIPTOR_ARITY));
    debug_assert!(!root_artifact_ref.is_empty());
    Ok(RemoteExecutionClosureDescriptor {
        descriptor_ref: canonical_hash(value),
        root_artifact_ref,
        dependency_refs,
        closure_digest_ref: record_optional_ref(&fields[3], "closure-digest")?,
        artifact_kind: record_string(&fields[4], "artifact-kind")?,
        size_bound_ref: record_ref(&fields[5], "size-bound")?,
        effect_manifest_ref: record_ref(&fields[6], "effect-manifest")?,
        handler_profile: record_string(&fields[7], "handler-profile")?,
        policy_refs: record_ref_sequence(&fields[8], "policy")?,
        evidence_refs: record_ref_sequence(&fields[9], "evidence")?,
        replay_nonce_ref: replay_nonce_from_evidence(&fields[9])?,
        value: value.clone(),
    })
}

fn refs_with_required(refs: &[String], required_ref: &str) -> Result<Vec<String>> {
    validate_refs(refs, "remote execution evidence ref")?;
    validate_ref(required_ref, molten_preserves_core::view::FieldLabel("remote execution required evidence ref"))?;
    let mut combined = refs.to_vec();
    push_bounded(&mut combined, required_ref.to_string(), MAX_JOB_REFS, "remote execution evidence refs")?;
    Ok(combined)
}

/// The last ref of the descriptor's ascending evidence sequence, read back as its replay nonce.
fn replay_nonce_from_evidence(value: &PackedValue) -> Result<String> {
    record_ref_sequence(value, "evidence")?
        .last()
        .cloned()
        .ok_or_else(|| WorkflowError::rejected("remote execution closure descriptor missing replay nonce"))
}
