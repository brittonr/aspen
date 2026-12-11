//! One-line operator summaries of job graphs and receipts.

fn optional(value: Option<String>) -> String {
    value.unwrap_or_else(|| "-".to_string())
}

fn schedule_summary(receipt: super::super::JobWorkerScheduleReceipt) -> String {
    format!(
        "job worker schedule decision={} job={} request={} queue={} lease={} token={} worker={} result={} diagnostics={}",
        receipt.decision,
        receipt.job_ref,
        receipt.request_ref,
        receipt.queue_key,
        receipt.lease_key,
        optional(receipt.token_ref),
        optional(receipt.worker_receipt_ref),
        optional(receipt.result_ref),
        receipt.diagnostics.join(";")
    )
}

fn worker_receipt_summary(receipt: super::super::JobWorkerReceipt) -> String {
    format!(
        "job worker receipt decision={} job={} request={} result={} status={} diagnostics={}",
        receipt.decision,
        optional(receipt.job_ref),
        optional(receipt.request_ref),
        receipt.result_ref,
        receipt.status_refs.len(),
        receipt.diagnostics.join(";")
    )
}

fn worker_result_summary(result: super::super::JobWorkerResult) -> String {
    format!(
        "job worker result decision={} job={} target={} execution={} outputs={} diagnostics={}",
        result.decision,
        result.job_ref,
        result.target_peer,
        optional(result.execution_receipt_ref),
        result.output_refs.len(),
        result.diagnostics.join(";")
    )
}

fn job_receipt_summary(receipt: super::super::JobReceipt) -> String {
    format!(
        "job receipt operation={} decision={} job={} request={} stage={} outputs={}",
        receipt.operation,
        receipt.decision,
        optional(receipt.job_ref),
        optional(receipt.request_ref),
        optional(receipt.stage_id),
        receipt.output_refs.len()
    )
}

/// The summary of the first receipt kind `value` parses as: worker schedule, worker receipt, worker
/// result, job receipt, or blob-ref job receipt.
pub fn receipt_summary(value: &super::super::IoValue) -> super::super::Result<String> {
    if let Ok(receipt) = super::super::parse_job_worker_schedule_receipt_value(value) {
        return Ok(schedule_summary(receipt));
    }
    if let Ok(receipt) = super::super::parse_job_worker_receipt_value(value) {
        return Ok(worker_receipt_summary(receipt));
    }
    if let Ok(result) = super::super::parse_job_worker_result_value(value) {
        return Ok(worker_result_summary(result));
    }
    let receipt =
        super::super::parse_job_receipt(value).or_else(|_| super::super::parse_blob_ref_job_receipt_value(value))?;
    Ok(job_receipt_summary(receipt))
}

pub fn dag_summary(dag: &super::super::JobDag) -> String {
    format!(
        "job dag {} nodes={} edges={} outputs={}",
        dag.job_ref,
        dag.nodes.len(),
        dag.edges.len(),
        dag.output_roots.join(",")
    )
}
