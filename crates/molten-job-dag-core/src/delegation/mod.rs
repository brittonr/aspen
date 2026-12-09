//! Worker delegation records: the worker request a coordinator hands a target peer, the
//! assignment, status, result and receipt records the worker writes for it, the local worker
//! schedule receipt, and the replay check that binds a schedule to its request and result.
//!
//! Record types are generic over the value type `V` of the canonical record they carry,
//! `PackedValue` by default. The builders that read a request (`WorkerStatusValueInput`,
//! `WorkerResultValueInput`, `WorkerReceiptValueInput`, `job_worker_assignment_value`) and the
//! replay input borrow records of any value type, because they read only the records' refs and
//! ids: the `molten` shell passes its own records without converting them. The remote-dataspace
//! delivery a worker answers enters as a [`DeliveryBinding`] of the three strings these records
//! bind.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod ask;
mod readers;
mod records;
mod rerun;
mod timetable;

pub use ask::*;
pub use readers::*;
pub use records::*;
pub use rerun::*;
pub use timetable::*;

use crate::codec::*;
use crate::denial::*;
use crate::limits::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobWorkerRequest<V = PackedValue> {
    pub request_ref: String,
    pub job_ref: String,
    pub target_peer: String,
    pub stage_ids: Vec<String>,
    pub sync_ref: String,
    pub admission_ref: String,
    pub execution_request_ref: String,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub peer_bootstrap_refs: Vec<String>,
    pub node_identity_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobWorkerResult<V = PackedValue> {
    pub result_ref: String,
    pub decision: String,
    pub job_ref: String,
    pub target_peer: String,
    pub execution_receipt_ref: Option<String>,
    pub output_refs: Vec<String>,
    pub stage_receipt_refs: Vec<(String, String)>,
    pub resource_receipt_refs: Vec<String>,
    pub delivery_log_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobWorkerReceipt<V = PackedValue> {
    pub receipt_ref: String,
    pub decision: String,
    pub job_ref: Option<String>,
    pub request_ref: Option<String>,
    pub assignment_ref: String,
    pub status_refs: Vec<String>,
    pub result_ref: String,
    pub execution_receipt_ref: Option<String>,
    pub delivery_log_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobWorkerScheduleReceipt<V = PackedValue> {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub job_ref: String,
    pub request_ref: String,
    pub queue_key: String,
    pub lease_key: String,
    pub worker_session: String,
    pub coordination_report_ref: String,
    pub token_ref: Option<String>,
    pub worker_receipt_ref: Option<String>,
    pub result_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub refs: Vec<String>,
    pub value: V,
}

/// A schedule receipt with the request and optional result it claims to have run, and the stage
/// order, outputs and diagnostics a replay expects. The records may carry any value type.
#[derive(Debug)]
pub struct JobWorkerScheduleReplayInput<'a, V = PackedValue> {
    pub schedule: &'a JobWorkerScheduleReceipt<V>,
    pub request: &'a JobWorkerRequest<V>,
    pub result: Option<&'a JobWorkerResult<V>>,
    pub expected_stage_order: &'a [String],
    pub expected_output_refs: &'a [String],
    pub expected_diagnostics: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobWorkerScheduleReplayReport<V = PackedValue> {
    pub replay_ref: String,
    pub decision: String,
    pub completed_indices: Vec<u64>,
    pub diagnostics: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, Copy)]
pub struct JobWorkerRequestValueInput<'a> {
    pub job_ref: &'a str,
    pub target_peer: &'a str,
    pub stage_ids: &'a [String],
    pub sync_ref: &'a str,
    pub admission_ref: &'a str,
    pub execution_request_ref: &'a str,
    pub authority_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub peer_bootstrap_refs: &'a [String],
    pub node_identity_refs: &'a [String],
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct JobWorkerScheduleReceiptValueInput<'a> {
    pub operation: &'a str,
    pub decision: &'a str,
    pub job_ref: &'a str,
    pub request_ref: &'a str,
    pub queue_key: &'a str,
    pub lease_key: &'a str,
    pub worker_session: &'a str,
    pub coordination_report_ref: &'a str,
    pub enqueue_receipt_ref: Option<&'a str>,
    pub enqueue_duplicate_receipt_ref: Option<&'a str>,
    pub dequeue_receipt_ref: Option<&'a str>,
    pub lease_receipt_ref: Option<&'a str>,
    pub release_receipt_ref: Option<&'a str>,
    pub token_ref: Option<&'a str>,
    pub worker_receipt_ref: Option<&'a str>,
    pub result_ref: Option<&'a str>,
    pub diagnostics: &'a [String],
    pub refs: &'a [String],
    pub checks: &'a [(&'a str, &'a str)],
}

/// The remote-dataspace delivery a worker answers, as the assignment and status records bind it:
/// the sending peer, the delivered envelope's ref, and its operation ref.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryBinding<'a> {
    pub from_peer: &'a str,
    pub envelope_ref: &'a str,
    pub operation_ref: &'a str,
}

/// A worker status record for `request` in `state`, bound to the delivery it answers.
#[derive(Debug)]
pub struct WorkerStatusValueInput<'a, V = PackedValue> {
    pub request: &'a JobWorkerRequest<V>,
    pub delivery: DeliveryBinding<'a>,
    pub state: &'a str,
    pub execution_receipt_ref: Option<&'a str>,
    pub diagnostics: &'a [String],
    pub checks: &'a [(&'a str, &'a str)],
}

/// A worker result record for `request`; `checks` precede the appended `canonical-result` check.
#[derive(Debug)]
pub struct WorkerResultValueInput<'a, V = PackedValue> {
    pub decision: &'a str,
    pub request: &'a JobWorkerRequest<V>,
    pub execution_receipt_ref: Option<&'a str>,
    pub output_refs: &'a [String],
    pub stage_receipt_refs: &'a [(String, String)],
    pub resource_receipt_refs: &'a [String],
    pub delivery_log_ref: Option<&'a str>,
    pub diagnostics: &'a [String],
    pub checks: &'a [(&'a str, &'a str)],
}

/// A worker receipt record; `request` is absent when the delivered request did not parse.
#[derive(Debug)]
pub struct WorkerReceiptValueInput<'a, V = PackedValue> {
    pub decision: &'a str,
    pub request: Option<&'a JobWorkerRequest<V>>,
    pub assignment_ref: &'a str,
    pub status_refs: &'a [String],
    pub result_ref: &'a str,
    pub execution_receipt_ref: Option<&'a str>,
    pub delivery_log_ref: Option<&'a str>,
    pub diagnostics: &'a [String],
    pub checks: &'a [(&'a str, &'a str)],
}

/// `Clone` and `Copy` for borrowing inputs without requiring them of the borrowed value type, which
/// `derive` would.
macro_rules! borrowed_copy {
    ($($name:ident),* $(,)?) => {
        $(
            impl<V> Clone for $name<'_, V> {
                fn clone(&self) -> Self {
                    *self
                }
            }

            impl<V> Copy for $name<'_, V> {}
        )*
    };
}

borrowed_copy!(
    JobWorkerScheduleReplayInput,
    WorkerStatusValueInput,
    WorkerResultValueInput,
    WorkerReceiptValueInput
);

revalue!(JobWorkerRequest {
    request_ref, job_ref, target_peer, stage_ids, sync_ref, admission_ref, execution_request_ref, authority_refs,
    resource_refs, peer_bootstrap_refs, node_identity_refs, evidence_refs
} values { value });
revalue!(JobWorkerResult {
    result_ref, decision, job_ref, target_peer, execution_receipt_ref, output_refs, stage_receipt_refs,
    resource_receipt_refs, delivery_log_ref, diagnostics, checks
} values { value });
revalue!(JobWorkerReceipt {
    receipt_ref, decision, job_ref, request_ref, assignment_ref, status_refs, result_ref, execution_receipt_ref,
    delivery_log_ref, diagnostics
} values { value });
revalue!(JobWorkerScheduleReceipt {
    receipt_ref, operation, decision, job_ref, request_ref, queue_key, lease_key, worker_session,
    coordination_report_ref, token_ref, worker_receipt_ref, result_ref, diagnostics, refs
} values { value });
revalue!(JobWorkerScheduleReplayReport { replay_ref, decision, completed_indices, diagnostics } values { value });
