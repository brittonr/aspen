//! Transport-neutral sync requests.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const SYNC_REQUEST_ARITY: u64 = 8;

pub fn sync_request_value(input: SyncRequestValueInput<'_>) -> Result<PackedValue> {
    validate_ref(input.job_ref, molten_preserves_core::view::FieldLabel("job sync request job ref"))?;
    validate_node_ids(input.stage_ids)?;
    validate_non_empty(input.target_peer, molten_preserves_core::view::FieldLabel("job sync target peer"))?;
    validate_refs(input.policy_refs, "job sync policy ref")?;
    validate_refs(input.capability_refs, "job sync capability ref")?;
    validate_refs(input.evidence_refs, "job sync evidence ref")?;
    Ok(record("job-sync-request-v1", vec![
        string(molten_preserves_core::schema::JOB_SYNC_REQUEST_SCHEMA),
        record("job", vec![string(input.job_ref)]),
        record("stages", vec![strings_value(input.stage_ids)]),
        record("target-peer", vec![string(input.target_peer)]),
        record("policy", vec![sorted_refs_value(input.policy_refs)]),
        record("capability", vec![sorted_refs_value(input.capability_refs)]),
        record("evidence", vec![sorted_refs_value(input.evidence_refs)]),
        passing_checks(&["transport-neutral", "no-execution", "full-ref-identity"]),
    ]))
}

pub fn parse_sync_request_value(value: &PackedValue) -> Result<SyncRequest> {
    let fields = top_record(value, "job-sync-request-v1", SYNC_REQUEST_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_SYNC_REQUEST_SCHEMA,
        molten_preserves_core::view::FieldLabel("job sync request"),
    )?;
    let checks = parse_checks(&fields[7])?;
    require_check(&checks, "no-execution", molten_preserves_core::view::FieldLabel("job sync request"))?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(SYNC_REQUEST_ARITY));
    debug_assert!(!checks.is_empty());
    Ok(SyncRequest {
        request_ref: canonical_hash(value),
        job_ref: record_ref(&fields[1], "job")?,
        stage_ids: record_node_id_sequence(&fields[2], "stages")?,
        target_peer: record_string(&fields[3], "target-peer")?,
        policy_refs: record_ref_sequence(&fields[4], "policy")?,
        capability_refs: record_ref_sequence(&fields[5], "capability")?,
        evidence_refs: record_ref_sequence(&fields[6], "evidence")?,
        value: value.clone(),
    })
}
