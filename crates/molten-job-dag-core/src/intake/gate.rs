//! Target-side admission requests.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const ADMISSION_REQUEST_ARITY: u64 = 10;

pub fn admission_request_value(input: AdmissionRequestValueInput<'_>) -> Result<PackedValue> {
    validate_ref(input.job_ref, molten_preserves_core::view::FieldLabel("job admission request job ref"))?;
    validate_ref(input.sync_ref, molten_preserves_core::view::FieldLabel("job admission request sync ref"))?;
    validate_node_ids(input.stage_ids)?;
    validate_non_empty(input.target_peer, molten_preserves_core::view::FieldLabel("job admission target peer"))?;
    validate_refs(input.policy_refs, "job admission policy ref")?;
    validate_refs(input.capability_refs, "job admission capability ref")?;
    validate_refs(input.evidence_refs, "job admission evidence ref")?;
    validate_refs(input.resource_refs, "job admission resource ref")?;
    debug_assert!(!input.target_peer.is_empty());
    debug_assert!(!input.job_ref.is_empty());
    Ok(record("job-admission-request-v1", vec![
        string(molten_preserves_core::schema::JOB_ADMISSION_REQUEST_SCHEMA),
        record("job", vec![string(input.job_ref)]),
        record("sync", vec![string(input.sync_ref)]),
        record("stages", vec![strings_value(input.stage_ids)]),
        record("target-peer", vec![string(input.target_peer)]),
        record("policy", vec![sorted_refs_value(input.policy_refs)]),
        record("capability", vec![sorted_refs_value(input.capability_refs)]),
        record("evidence", vec![sorted_refs_value(input.evidence_refs)]),
        record("resource", vec![sorted_refs_value(input.resource_refs)]),
        passing_checks(&["target-side-admission", "no-execution", "full-ref-identity"]),
    ]))
}

pub fn parse_admission_request_value(value: &PackedValue) -> Result<AdmissionRequest> {
    let fields = top_record(value, "job-admission-request-v1", ADMISSION_REQUEST_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_ADMISSION_REQUEST_SCHEMA,
        molten_preserves_core::view::FieldLabel("job admission request"),
    )?;
    let checks = parse_checks(&fields[9])?;
    require_check(&checks, "no-execution", molten_preserves_core::view::FieldLabel("job admission request"))?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(ADMISSION_REQUEST_ARITY));
    debug_assert!(!checks.is_empty());
    Ok(AdmissionRequest {
        request_ref: canonical_hash(value),
        job_ref: record_ref(&fields[1], "job")?,
        sync_ref: record_ref(&fields[2], "sync")?,
        stage_ids: record_node_id_sequence(&fields[3], "stages")?,
        target_peer: record_string(&fields[4], "target-peer")?,
        policy_refs: record_ref_sequence(&fields[5], "policy")?,
        capability_refs: record_ref_sequence(&fields[6], "capability")?,
        evidence_refs: record_ref_sequence(&fields[7], "evidence")?,
        resource_refs: record_ref_sequence(&fields[8], "resource")?,
        value: value.clone(),
    })
}
