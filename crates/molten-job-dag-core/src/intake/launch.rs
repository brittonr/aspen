//! Target-side execution requests.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const EXECUTION_REQUEST_ARITY: u64 = 12;

pub fn execution_request_value(input: ExecutionRequestValueInput<'_>) -> Result<PackedValue> {
    validate_ref(input.job_ref, molten_preserves_core::view::FieldLabel("job execution request job ref"))?;
    validate_ref(input.admission_ref, molten_preserves_core::view::FieldLabel("job execution admission receipt ref"))?;
    validate_node_ids(input.stage_ids)?;
    validate_non_empty(input.target_peer, molten_preserves_core::view::FieldLabel("job execution target peer"))?;
    validate_ref(
        input.storage_profile_ref,
        molten_preserves_core::view::FieldLabel("job execution storage profile ref"),
    )?;
    validate_ref(input.cache_profile_ref, molten_preserves_core::view::FieldLabel("job execution cache profile ref"))?;
    validate_ref(input.chunk_profile_ref, molten_preserves_core::view::FieldLabel("job execution chunk profile ref"))?;
    validate_refs(input.policy_refs, "job execution policy ref")?;
    validate_refs(input.capability_refs, "job execution capability ref")?;
    validate_refs(input.resource_refs, "job execution resource ref")?;
    debug_assert!(!input.target_peer.is_empty());
    debug_assert!(!input.stage_ids.is_empty());
    Ok(record("job-execution-request-v1", vec![
        string(molten_preserves_core::schema::JOB_EXECUTION_REQUEST_SCHEMA),
        record("job", vec![string(input.job_ref)]),
        record("admission", vec![string(input.admission_ref)]),
        record("target-peer", vec![string(input.target_peer)]),
        record("stages", vec![strings_value(input.stage_ids)]),
        record("storage", vec![string(input.storage_profile_ref)]),
        record("cache", vec![string(input.cache_profile_ref)]),
        record("chunks", vec![string(input.chunk_profile_ref)]),
        record("policy", vec![sorted_refs_value(input.policy_refs)]),
        record("capability", vec![sorted_refs_value(input.capability_refs)]),
        record("resource", vec![sorted_refs_value(input.resource_refs)]),
        passing_checks(&[
            "admission-required",
            "target-state-only",
            "no-source-registry",
            "full-ref-identity",
        ]),
    ]))
}

pub fn parse_execution_request_value(value: &PackedValue) -> Result<ExecutionRequest> {
    let fields = top_record(value, "job-execution-request-v1", EXECUTION_REQUEST_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_EXECUTION_REQUEST_SCHEMA,
        molten_preserves_core::view::FieldLabel("job execution request"),
    )?;
    let checks = parse_checks(&fields[11])?;
    for required in ["admission-required", "target-state-only", "no-source-registry"] {
        require_check(&checks, required, molten_preserves_core::view::FieldLabel("job execution request"))?;
    }
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(EXECUTION_REQUEST_ARITY));
    debug_assert!(checks.len() >= 3);
    Ok(ExecutionRequest {
        request_ref: canonical_hash(value),
        job_ref: record_ref(&fields[1], "job")?,
        admission_ref: record_ref(&fields[2], "admission")?,
        target_peer: record_string(&fields[3], "target-peer")?,
        stage_ids: record_node_id_sequence(&fields[4], "stages")?,
        storage_profile_ref: record_ref(&fields[5], "storage")?,
        cache_profile_ref: record_ref(&fields[6], "cache")?,
        chunk_profile_ref: record_ref(&fields[7], "chunks")?,
        policy_refs: record_ref_sequence(&fields[8], "policy")?,
        capability_refs: record_ref_sequence(&fields[9], "capability")?,
        resource_refs: record_ref_sequence(&fields[10], "resource")?,
        value: value.clone(),
    })
}
