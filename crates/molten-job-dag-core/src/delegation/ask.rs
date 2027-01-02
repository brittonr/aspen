//! The worker request a coordinator sends a target peer over the remote dataspace.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const WORKER_REQUEST_ARITY: u64 = 13;

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn worker_request_value(input: WorkerRequestValueInput<'_>) -> Result<PackedValue> {
    validate_ref(input.job_ref, molten_preserves_core::view::FieldLabel("job worker request job ref"))?;
    validate_non_empty(input.target_peer, molten_preserves_core::view::FieldLabel("job worker target peer"))?;
    validate_node_ids(input.stage_ids)?;
    validate_ref(input.sync_ref, molten_preserves_core::view::FieldLabel("job worker sync receipt ref"))?;
    validate_ref(input.admission_ref, molten_preserves_core::view::FieldLabel("job worker admission receipt ref"))?;
    validate_ref(
        input.execution_request_ref,
        molten_preserves_core::view::FieldLabel("job worker execution request ref"),
    )?;
    validate_refs(input.authority_refs, "job worker authority ref")?;
    validate_refs(input.resource_refs, "job worker resource ref")?;
    validate_refs(input.peer_bootstrap_refs, "job worker peer bootstrap ref")?;
    validate_refs(input.node_identity_refs, "job worker node identity ref")?;
    validate_refs(input.evidence_refs, "job worker evidence ref")?;
    debug_assert!(!input.target_peer.is_empty());
    debug_assert!(input.job_ref.starts_with("blake3:"));
    Ok(record("job-worker-request-v1", vec![
        string(molten_preserves_core::schema::JOB_WORKER_REQUEST_SCHEMA),
        record("job", vec![string(input.job_ref)]),
        record("target-peer", vec![string(input.target_peer)]),
        record("stages", vec![strings_value(input.stage_ids)]),
        record("sync", vec![string(input.sync_ref)]),
        record("admission", vec![string(input.admission_ref)]),
        record("execution-request", vec![string(input.execution_request_ref)]),
        record("authority", vec![sorted_refs_value(input.authority_refs)]),
        record("resource", vec![sorted_refs_value(input.resource_refs)]),
        record("peer-bootstrap", vec![sorted_refs_value(input.peer_bootstrap_refs)]),
        record("node-identity", vec![sorted_refs_value(input.node_identity_refs)]),
        record("evidence", vec![sorted_refs_value(input.evidence_refs)]),
        passing_checks(&[
            "target-admission-required",
            "loopback-execution-required",
            "remote-dataspace-carrier",
            "transport-is-not-authority",
            "target-state-only",
            "no-mobile-closures",
            "full-ref-identity",
        ]),
    ]))
}

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn parse_worker_request_value(
    value: &PackedValue,
    order: &impl crate::graph::AmbientTokenOrder,
) -> Result<WorkerRequest> {
    reject_worker_ambient_tokens(value, order)?;
    let fields = top_record(value, "job-worker-request-v1", WORKER_REQUEST_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_WORKER_REQUEST_SCHEMA,
        molten_preserves_core::view::FieldLabel("job worker request"),
    )?;
    let checks = parse_checks(&fields[12])?;
    require_check(&checks, "target-admission-required", molten_preserves_core::view::FieldLabel("job worker request"))?;
    require_check(
        &checks,
        "loopback-execution-required",
        molten_preserves_core::view::FieldLabel("job worker request"),
    )?;
    require_check(&checks, "remote-dataspace-carrier", molten_preserves_core::view::FieldLabel("job worker request"))?;
    require_check(
        &checks,
        "transport-is-not-authority",
        molten_preserves_core::view::FieldLabel("job worker request"),
    )?;
    require_check(&checks, "target-state-only", molten_preserves_core::view::FieldLabel("job worker request"))?;
    require_check(&checks, "no-mobile-closures", molten_preserves_core::view::FieldLabel("job worker request"))?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(WORKER_REQUEST_ARITY));
    debug_assert!(!checks.is_empty());
    Ok(WorkerRequest {
        request_ref: canonical_hash(value),
        job_ref: record_ref(&fields[1], "job")?,
        target_peer: record_string(&fields[2], "target-peer")?,
        stage_ids: record_node_id_sequence(&fields[3], "stages")?,
        sync_ref: record_ref(&fields[4], "sync")?,
        admission_ref: record_ref(&fields[5], "admission")?,
        execution_request_ref: record_ref(&fields[6], "execution-request")?,
        authority_refs: record_ref_sequence(&fields[7], "authority")?,
        resource_refs: record_ref_sequence(&fields[8], "resource")?,
        peer_bootstrap_refs: record_ref_sequence(&fields[9], "peer-bootstrap")?,
        node_identity_refs: record_ref_sequence(&fields[10], "node-identity")?,
        evidence_refs: record_ref_sequence(&fields[11], "evidence")?,
        value: value.clone(),
    })
}
