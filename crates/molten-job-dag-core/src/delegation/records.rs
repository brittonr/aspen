//! The records a worker writes for a delivered request: assignment, status, result and receipt,
//! with the stage-to-receipt pairing its result carries.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const RESULT_REFS_LABEL: &str = "job worker result refs";
const RECEIPT_REFS_LABEL: &str = "job worker receipt refs";
const STAGE_RECEIPTS_LABEL: &str = "job worker stage receipts";

/// The assignment of `request` to the worker that received it through `delivery`.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn worker_assignment_value<V>(request: &WorkerRequest<V>, delivery: DeliveryBinding<'_>) -> PackedValue {
    record("job-worker-assignment-v1", vec![
        string(molten_preserves_core::schema::JOB_WORKER_ASSIGNMENT_SCHEMA),
        record("request", vec![string(&request.request_ref)]),
        record("job", vec![string(&request.job_ref)]),
        record("target-peer", vec![string(&request.target_peer)]),
        record("stages", vec![strings_value(&request.stage_ids)]),
        record("from-peer", vec![string(delivery.from_peer)]),
        record("delivery-envelope", vec![string(delivery.envelope_ref)]),
        record("operation-ref", vec![string(delivery.operation_ref)]),
        record("execution-request", vec![string(&request.execution_request_ref)]),
        passing_checks(&[
            "request-assigned-to-target",
            "remote-dataspace-envelope-bound",
            "delivery-operation-ref-bound",
            "transport-is-not-authority",
        ]),
    ])
}

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn worker_status_value<V>(input: WorkerStatusValueInput<'_, V>) -> Result<PackedValue> {
    validate_worker_state(input.state)?;
    let mut refs = vec![
        input.request.request_ref.clone(),
        input.delivery.envelope_ref.to_string(),
        input.delivery.operation_ref.to_string(),
    ];
    if let Some(execution_receipt_ref) = input.execution_receipt_ref {
        push_bounded(&mut refs, execution_receipt_ref.to_string(), MAX_JOB_REFS, "job worker status refs")?;
    }
    let mut status_checks = input.checks.to_vec();
    status_checks.push(("canonical-status", "pass"));
    status_checks.push(("delivery-operation-ref-bound", "pass"));
    debug_assert!(refs.len() >= 3);
    debug_assert!(status_checks.len() >= 2);
    Ok(record("job-worker-status-v1", vec![
        string(molten_preserves_core::schema::JOB_WORKER_STATUS_SCHEMA),
        record("request", vec![string(&input.request.request_ref)]),
        record("job", vec![string(&input.request.job_ref)]),
        record("target-peer", vec![string(&input.request.target_peer)]),
        record("state", vec![string(input.state)]),
        record("delivery-envelope", vec![string(input.delivery.envelope_ref)]),
        record("operation-ref", vec![string(input.delivery.operation_ref)]),
        record("execution-receipt", vec![optional_ref_value(input.execution_receipt_ref)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        record("refs", vec![sorted_refs_value(&refs)]),
        checks_value(&status_checks),
    ]))
}

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn worker_result_value<V>(input: WorkerResultValueInput<'_, V>) -> Result<PackedValue> {
    validate_worker_decision(input.decision)?;
    validate_refs(input.output_refs, "job worker output ref")?;
    validate_stage_receipt_refs(input.stage_receipt_refs)?;
    validate_refs(input.resource_receipt_refs, "job worker resource receipt ref")?;
    validate_optional_ref(input.delivery_log_ref, "job worker delivery log ref")?;
    let refs = result_refs(&input)?;
    let stage_values = input
        .stage_receipt_refs
        .iter()
        .map(|(stage_id, receipt_ref)| record("stage", vec![string(stage_id), string(receipt_ref)]))
        .collect::<Vec<_>>();
    let mut checks = input.checks.to_vec();
    checks.push(("canonical-result", "pass"));
    debug_assert_eq!(stage_values.len(), input.stage_receipt_refs.len());
    debug_assert!(!checks.is_empty());
    Ok(record("job-worker-result-v1", vec![
        string(molten_preserves_core::schema::JOB_WORKER_RESULT_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("job", vec![string(&input.request.job_ref)]),
        record("target-peer", vec![string(&input.request.target_peer)]),
        record("execution-receipt", vec![optional_ref_value(input.execution_receipt_ref)]),
        record("outputs", vec![refs_sequence(input.output_refs)]),
        record("stage-receipts", vec![sequence(stage_values)]),
        record("resource", vec![refs_sequence(input.resource_receipt_refs)]),
        record("delivery-log", vec![optional_ref_value(input.delivery_log_ref)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        record("refs", vec![sorted_refs_value(&refs)]),
        checks_value(&checks),
    ]))
}

/// Every ref a worker result binds, before sorting: the request's refs, then the execution
/// receipt, outputs, stage receipts, resource receipts and delivery log.
fn result_refs<V>(input: &WorkerResultValueInput<'_, V>) -> Result<Vec<String>> {
    let mut refs = vec![
        input.request.request_ref.clone(),
        input.request.job_ref.clone(),
        input.request.sync_ref.clone(),
        input.request.admission_ref.clone(),
        input.request.execution_request_ref.clone(),
    ];
    if let Some(execution_receipt_ref) = input.execution_receipt_ref {
        push_bounded(&mut refs, execution_receipt_ref.to_string(), MAX_JOB_REFS, RESULT_REFS_LABEL)?;
    }
    extend_cloned_bounded(&mut refs, input.output_refs, MAX_JOB_REFS, RESULT_REFS_LABEL)?;
    for (_, receipt_ref) in input.stage_receipt_refs {
        push_bounded(&mut refs, receipt_ref.clone(), MAX_JOB_REFS, RESULT_REFS_LABEL)?;
    }
    extend_cloned_bounded(&mut refs, input.resource_receipt_refs, MAX_JOB_REFS, RESULT_REFS_LABEL)?;
    if let Some(delivery_log_ref) = input.delivery_log_ref {
        push_bounded(&mut refs, delivery_log_ref.to_string(), MAX_JOB_REFS, RESULT_REFS_LABEL)?;
    }
    debug_assert!(refs.len() >= 5);
    debug_assert_eq!(refs[0], input.request.request_ref);
    Ok(refs)
}

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn worker_receipt_value<V>(input: WorkerReceiptValueInput<'_, V>) -> Result<PackedValue> {
    validate_worker_decision(input.decision)?;
    validate_ref(input.assignment_ref, molten_preserves_core::view::FieldLabel("job worker assignment ref"))?;
    validate_refs(input.status_refs, "job worker status ref")?;
    validate_ref(input.result_ref, molten_preserves_core::view::FieldLabel("job worker result ref"))?;
    validate_optional_ref(input.execution_receipt_ref, "job worker execution receipt ref")?;
    validate_optional_ref(input.delivery_log_ref, "job worker delivery log ref")?;
    let request_ref = input.request.map(|request| request.request_ref.as_str());
    let job_ref = input.request.map(|request| request.job_ref.as_str());
    let refs = receipt_refs(&input)?;
    let mut checks = input.checks.to_vec();
    checks.push(("canonical-receipt", "pass"));
    debug_assert!(refs.len() >= 2);
    debug_assert!(!checks.is_empty());
    Ok(record("job-worker-receipt-v1", vec![
        string(molten_preserves_core::schema::JOB_WORKER_RECEIPT_SCHEMA),
        record("operation", vec![string("worker-execute")]),
        record("decision", vec![string(input.decision)]),
        record("job", vec![optional_ref_value(job_ref)]),
        record("request", vec![optional_ref_value(request_ref)]),
        record("assignment", vec![string(input.assignment_ref)]),
        record("status", vec![refs_sequence(input.status_refs)]),
        record("result", vec![string(input.result_ref)]),
        record("execution-receipt", vec![optional_ref_value(input.execution_receipt_ref)]),
        record("delivery-log", vec![optional_ref_value(input.delivery_log_ref)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        record("refs", vec![sorted_refs_value(&refs)]),
        checks_value(&checks),
    ]))
}

/// Every ref a worker receipt binds, before sorting.
fn receipt_refs<V>(input: &WorkerReceiptValueInput<'_, V>) -> Result<Vec<String>> {
    let mut refs = vec![input.assignment_ref.to_string(), input.result_ref.to_string()];
    extend_cloned_bounded(&mut refs, input.status_refs, MAX_JOB_REFS, RECEIPT_REFS_LABEL)?;
    if let Some(request) = input.request {
        push_bounded(&mut refs, request.request_ref.clone(), MAX_JOB_REFS, RECEIPT_REFS_LABEL)?;
        push_bounded(&mut refs, request.job_ref.clone(), MAX_JOB_REFS, RECEIPT_REFS_LABEL)?;
    }
    if let Some(execution_receipt_ref) = input.execution_receipt_ref {
        push_bounded(&mut refs, execution_receipt_ref.to_string(), MAX_JOB_REFS, RECEIPT_REFS_LABEL)?;
    }
    if let Some(delivery_log_ref) = input.delivery_log_ref {
        push_bounded(&mut refs, delivery_log_ref.to_string(), MAX_JOB_REFS, RECEIPT_REFS_LABEL)?;
    }
    Ok(refs)
}

/// The `(stage, receipt)` pairs of `stage_order` and `receipt_refs`, zipped to the shorter of the
/// two, each stage id and receipt ref checked.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn worker_stage_receipts(stage_order: &[String], receipt_refs: &[String]) -> Result<Vec<(String, String)>> {
    ensure_count_at_most(stage_order.len(), MAX_JOB_NODES, STAGE_RECEIPTS_LABEL)?;
    ensure_count_at_most(receipt_refs.len(), MAX_JOB_NODES, STAGE_RECEIPTS_LABEL)?;
    let mut stage_receipts = Vec::with_capacity(stage_order.len().min(receipt_refs.len()));
    for (stage_id, receipt_ref) in stage_order.iter().zip(receipt_refs.iter()) {
        validate_node_id(stage_id)?;
        validate_ref(receipt_ref, molten_preserves_core::view::FieldLabel("job worker stage receipt ref"))?;
        push_bounded(
            &mut stage_receipts,
            (stage_id.clone(), receipt_ref.clone()),
            MAX_JOB_NODES,
            STAGE_RECEIPTS_LABEL,
        )?;
    }
    Ok(stage_receipts)
}

fn validate_stage_receipt_refs(stage_receipts: &[(String, String)]) -> Result<()> {
    ensure_count_at_most(stage_receipts.len(), MAX_JOB_NODES, STAGE_RECEIPTS_LABEL)?;
    for (stage_id, receipt_ref) in stage_receipts {
        validate_node_id(stage_id)?;
        validate_ref(receipt_ref, molten_preserves_core::view::FieldLabel("job worker stage receipt ref"))?;
    }
    Ok(())
}
