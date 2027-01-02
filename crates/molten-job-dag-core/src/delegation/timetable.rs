//! The local worker schedule receipt: the coordination queue, lease and token a worker run went
//! through, with the worker receipt and result it produced.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const SCHEDULE_REFS_LABEL: &str = "job worker schedule refs";
const OPTIONAL_REF_COUNT: usize = 8;

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn worker_schedule_receipt_value(input: WorkerScheduleReceiptValueInput<'_>) -> Result<PackedValue> {
    validate_non_empty(input.operation, molten_preserves_core::view::FieldLabel("job worker schedule operation"))?;
    validate_decision(input.decision)?;
    validate_ref(input.job_ref, molten_preserves_core::view::FieldLabel("job worker schedule job ref"))?;
    validate_ref(input.request_ref, molten_preserves_core::view::FieldLabel("job worker schedule request ref"))?;
    validate_non_empty(input.queue_key, molten_preserves_core::view::FieldLabel("job worker schedule queue key"))?;
    validate_non_empty(input.lease_key, molten_preserves_core::view::FieldLabel("job worker schedule lease key"))?;
    validate_non_empty(
        input.worker_session,
        molten_preserves_core::view::FieldLabel("job worker schedule worker session"),
    )?;
    validate_ref(
        input.coordination_report_ref,
        molten_preserves_core::view::FieldLabel("job worker schedule coordination report ref"),
    )?;
    validate_present_refs(&optional_refs(&input))?;
    validate_refs(input.refs, SCHEDULE_REFS_LABEL)?;
    ensure_count_at_most(input.diagnostics.len(), MAX_JOB_REFS, "job worker schedule diagnostics")?;
    let refs = collected_refs(&input)?;
    let checks = checked_pairs(&input);
    debug_assert!(refs.len() >= 3);
    debug_assert!(checks.len() >= 4);
    Ok(record("job-worker-schedule-receipt-v1", vec![
        string(molten_preserves_core::schema::JOB_WORKER_SCHEDULE_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("job", vec![string(input.job_ref)]),
        record("request", vec![string(input.request_ref)]),
        record("queue-key", vec![string(input.queue_key)]),
        record("lease-key", vec![string(input.lease_key)]),
        record("worker-session", vec![string(input.worker_session)]),
        record("coordination-report", vec![string(input.coordination_report_ref)]),
        record("enqueue", vec![optional_ref_value(input.enqueue_receipt_ref)]),
        record("enqueue-duplicate", vec![optional_ref_value(input.enqueue_duplicate_receipt_ref)]),
        record("dequeue", vec![optional_ref_value(input.dequeue_receipt_ref)]),
        record("lease", vec![optional_ref_value(input.lease_receipt_ref)]),
        record("release", vec![optional_ref_value(input.release_receipt_ref)]),
        record("token", vec![optional_ref_value(input.token_ref)]),
        record("worker-receipt", vec![optional_ref_value(input.worker_receipt_ref)]),
        record("result", vec![optional_ref_value(input.result_ref)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        record("refs", vec![sorted_refs_value(&refs)]),
        checks_value(&checks),
    ]))
}

/// The optional coordination and worker refs, each with the name its refusal reports.
fn optional_refs<'a>(
    input: &WorkerScheduleReceiptValueInput<'a>,
) -> [(&'static str, Option<&'a str>); OPTIONAL_REF_COUNT] {
    [
        ("enqueue receipt", input.enqueue_receipt_ref),
        ("enqueue duplicate receipt", input.enqueue_duplicate_receipt_ref),
        ("dequeue receipt", input.dequeue_receipt_ref),
        ("lease receipt", input.lease_receipt_ref),
        ("release receipt", input.release_receipt_ref),
        ("token", input.token_ref),
        ("worker receipt", input.worker_receipt_ref),
        ("result", input.result_ref),
    ]
}

fn validate_present_refs(pairs: &[(&str, Option<&str>)]) -> Result<()> {
    for (label, reference) in pairs {
        validate_optional_ref(*reference, &format!("job worker schedule {label} ref"))?;
    }
    Ok(())
}

/// Every ref the receipt binds, before sorting: job, request, coordination report, the present
/// optional refs, then the caller's refs.
fn collected_refs(input: &WorkerScheduleReceiptValueInput<'_>) -> Result<Vec<String>> {
    let mut refs = vec![
        input.job_ref.to_string(),
        input.request_ref.to_string(),
        input.coordination_report_ref.to_string(),
    ];
    let optional_count = optional_refs(input).into_iter().filter_map(|(_, reference)| reference).count();
    let next_len = refs.len().saturating_add(optional_count);
    ensure_count_at_most(next_len, MAX_JOB_REFS, SCHEDULE_REFS_LABEL)?;
    refs.extend(optional_refs(input).into_iter().filter_map(|(_, reference)| reference).map(str::to_string));
    extend_cloned_bounded(&mut refs, input.refs, MAX_JOB_REFS, SCHEDULE_REFS_LABEL)?;
    Ok(refs)
}

/// The caller's checks, then the receipt's own; `coordination-lease-bound` fails without a token.
fn checked_pairs<'a>(input: &WorkerScheduleReceiptValueInput<'a>) -> Vec<(&'a str, &'a str)> {
    let mut checks = input.checks.to_vec();
    checks.push(("coordination-queue-bound", "pass"));
    checks.push(("coordination-lease-bound", status(input.token_ref.is_some())));
    checks.push(("transport-is-not-authority", "pass"));
    checks.push(("canonical-receipt", "pass"));
    checks
}
