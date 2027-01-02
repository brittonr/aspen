//! Parsers for the worker result, worker receipt, and local worker schedule receipt.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const WORKER_RESULT_ARITY: u64 = 12;
const WORKER_RECEIPT_ARITY: u64 = 13;
const WORKER_SCHEDULE_RECEIPT_ARITY: u64 = 20;

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn parse_worker_result_value(value: &PackedValue) -> Result<WorkerResult> {
    let fields = top_record(value, "job-worker-result-v1", WORKER_RESULT_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_WORKER_RESULT_SCHEMA,
        molten_preserves_core::view::FieldLabel("job worker result"),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    validate_worker_decision(&decision)?;
    let checks = parse_checks(&fields[11])?;
    require_check(&checks, "canonical-result", molten_preserves_core::view::FieldLabel("job worker result"))?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(WORKER_RESULT_ARITY));
    debug_assert!(!decision.is_empty());
    Ok(WorkerResult {
        result_ref: canonical_hash(value),
        decision,
        job_ref: record_ref(&fields[2], "job")?,
        target_peer: record_string(&fields[3], "target-peer")?,
        execution_receipt_ref: record_optional_ref(&fields[4], "execution-receipt")?,
        output_refs: record_ref_sequence(&fields[5], "outputs")?,
        stage_receipt_refs: record_stage_receipt_sequence(&fields[6], "stage-receipts")?,
        resource_receipt_refs: record_ref_sequence(&fields[7], "resource")?,
        delivery_log_ref: record_optional_ref(&fields[8], "delivery-log")?,
        diagnostics: record_string_sequence(&fields[9], "diagnostics")?,
        checks,
        value: value.clone(),
    })
}

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn parse_worker_receipt_value(value: &PackedValue) -> Result<WorkerReceipt> {
    let fields = top_record(value, "job-worker-receipt-v1", WORKER_RECEIPT_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_WORKER_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("job worker receipt"),
    )?;
    let operation = record_string(&fields[1], "operation")?;
    if operation != "worker-execute" {
        return Err(WorkflowError::rejected(format!("unsupported job worker receipt operation {operation}")));
    }
    let decision = record_string(&fields[2], "decision")?;
    validate_worker_decision(&decision)?;
    require_check(
        &parse_checks(&fields[12])?,
        "canonical-receipt",
        molten_preserves_core::view::FieldLabel("job worker receipt"),
    )?;
    debug_assert_eq!(operation, "worker-execute");
    debug_assert!(!decision.is_empty());
    Ok(WorkerReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        job_ref: record_optional_ref(&fields[3], "job")?,
        request_ref: record_optional_ref(&fields[4], "request")?,
        assignment_ref: record_ref(&fields[5], "assignment")?,
        status_refs: record_ref_sequence(&fields[6], "status")?,
        result_ref: record_ref(&fields[7], "result")?,
        execution_receipt_ref: record_optional_ref(&fields[8], "execution-receipt")?,
        delivery_log_ref: record_optional_ref(&fields[9], "delivery-log")?,
        diagnostics: record_string_sequence(&fields[10], "diagnostics")?,
        value: value.clone(),
    })
}

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn parse_worker_schedule_receipt_value(value: &PackedValue) -> Result<WorkerScheduleReceipt> {
    let fields = top_record(value, "job-worker-schedule-receipt-v1", WORKER_SCHEDULE_RECEIPT_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_WORKER_SCHEDULE_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("job worker schedule receipt"),
    )?;
    let operation = record_string(&fields[1], "operation")?;
    if operation != "worker-schedule-local" {
        return Err(WorkflowError::rejected(format!("unsupported job worker schedule operation {operation}")));
    }
    let decision = record_string(&fields[2], "decision")?;
    validate_decision(&decision)?;
    require_check(
        &parse_checks(&fields[19])?,
        "canonical-receipt",
        molten_preserves_core::view::FieldLabel("job worker schedule receipt"),
    )?;
    debug_assert_eq!(operation, "worker-schedule-local");
    debug_assert!(!decision.is_empty());
    Ok(WorkerScheduleReceipt {
        receipt_ref: canonical_hash(value),
        operation,
        decision,
        job_ref: record_ref(&fields[3], "job")?,
        request_ref: record_ref(&fields[4], "request")?,
        queue_key: record_string(&fields[5], "queue-key")?,
        lease_key: record_string(&fields[6], "lease-key")?,
        worker_session: record_string(&fields[7], "worker-session")?,
        coordination_report_ref: record_ref(&fields[8], "coordination-report")?,
        token_ref: record_optional_ref(&fields[14], "token")?,
        worker_receipt_ref: record_optional_ref(&fields[15], "worker-receipt")?,
        result_ref: record_optional_ref(&fields[16], "result")?,
        diagnostics: record_string_sequence(&fields[17], "diagnostics")?,
        refs: record_ref_sequence(&fields[18], "refs")?,
        value: value.clone(),
    })
}
