//! Job receipts and outcome records: the generic job DAG receipt, target-side admission plans and
//! receipts, loopback execution receipts with their binding and readiness checks, blob-ref job
//! status and receipts with their preflight decision, and sync plans and loopback sync receipts.
//!
//! Records that carry a value are generic over it (`PackedValue` by default); inputs that borrow a
//! request or receipt are generic over that record's value type, so the `molten` shell builds the
//! same canonical bytes from the records it holds.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod launches;
mod payloads;
mod tally;
mod transfers;
mod verdicts;

pub use launches::*;
pub use payloads::*;
pub use tally::*;
pub use transfers::*;
pub use verdicts::*;

use crate::codec::*;
use crate::denial::*;
use crate::intake::*;
use crate::limits::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowReceipt<V = PackedValue> {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub job_ref: Option<String>,
    pub request_ref: Option<String>,
    pub stage_id: Option<String>,
    pub input_refs: Vec<String>,
    pub output_refs: Vec<String>,
    pub cache_ref: Option<String>,
    pub checks: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmissionStageVerdict {
    pub stage_id: String,
    pub decision: String,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmissionReceipt<V = PackedValue> {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub job_ref: String,
    pub request_ref: String,
    pub plan_ref: String,
    pub sync_ref: String,
    pub target_peer: String,
    pub closure_refs: Vec<String>,
    pub stage_order: Vec<String>,
    pub authority_receipt_refs: Vec<String>,
    pub source_gate_validation_refs: Vec<String>,
    pub resource_verdict: String,
    pub diagnostics: Vec<String>,
    pub refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

revalue!(WorkflowReceipt {
    receipt_ref, operation, decision, job_ref, request_ref, stage_id, input_refs, output_refs, cache_ref, checks
} values { value });
revalue!(AdmissionReceipt {
    receipt_ref, operation, decision, job_ref, request_ref, plan_ref, sync_ref, target_peer, closure_refs, stage_order,
    authority_receipt_refs, source_gate_validation_refs, resource_verdict, diagnostics, refs, checks
} values { value });

mod forms {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    type AdmissionReceipt<V> = super::AdmissionReceipt<V>;
    type AdmissionStageVerdict = super::AdmissionStageVerdict;
    type PackedValue = crate::codec::PackedValue;
    type AdmissionRequest<V> = crate::intake::AdmissionRequest<V>;
    type BlobRefSubmission<V> = crate::intake::BlobRefSubmission<V>;
    type ExecutionRequest<V> = crate::intake::ExecutionRequest<V>;
    type SyncRequest<V> = crate::intake::SyncRequest<V>;

    /// The fields of a `job-dag-receipt-v1`; `canonical-receipt` is appended to `checks`.
    #[derive(Debug, Clone, Copy)]
    pub struct WorkflowReceiptInput<'a> {
        pub operation: &'a str,
        pub decision: &'a str,
        pub job_ref: Option<&'a str>,
        pub request_ref: Option<&'a str>,
        pub stage_id: Option<&'a str>,
        pub input_refs: &'a [String],
        pub output_refs: &'a [String],
        pub cache_ref: Option<&'a str>,
        pub effect_refs: &'a [String],
        pub policy_refs: &'a [String],
        pub evidence_refs: &'a [String],
        pub diagnostics: &'a [String],
        pub checks: &'a [(&'a str, &'a str)],
    }

    /// The fields of a `job-admission-receipt-v1` over an admission request carrying `V` values.
    #[derive(Debug)]
    pub struct AdmissionReceiptValueInput<'a, V = PackedValue> {
        pub operation: &'a str,
        pub decision: &'a str,
        pub request: &'a AdmissionRequest<V>,
        pub plan_ref: &'a str,
        pub closure_refs: &'a [String],
        pub stage_order: &'a [String],
        pub authority_receipt_refs: &'a [String],
        pub source_gate_validation_refs: &'a [String],
        pub resource_verdict: &'a str,
        pub diagnostics: &'a [String],
        pub checks: &'a [(&'a str, &'a str)],
    }

    /// The fields of a `job-admission-plan-v1` over an admission request carrying `V` values.
    #[derive(Debug)]
    pub struct AdmissionPlanRecordInput<'a, V = PackedValue> {
        pub request: &'a AdmissionRequest<V>,
        pub closure_refs: &'a [String],
        pub stage_order: &'a [String],
        pub stage_verdicts: &'a [AdmissionStageVerdict],
        pub authority_receipt_refs: &'a [String],
        pub resource_verdict: &'a str,
        pub decision: &'a str,
        pub diagnostics: &'a [String],
        pub checks: &'a [(&'a str, &'a str)],
    }

    /// The fields of a loopback `job-execution-receipt-v1` over records carrying `V` values.
    #[derive(Debug)]
    pub struct ExecutionReceiptValueInput<'a, V = PackedValue> {
        pub decision: &'a str,
        pub request: &'a ExecutionRequest<V>,
        pub admission: &'a AdmissionReceipt<V>,
        pub stage_receipt_refs: &'a [String],
        pub output_refs: &'a [String],
        pub run_receipt_refs: &'a [String],
        pub diagnostics: &'a [String],
        pub checks: &'a [(&'a str, &'a str)],
    }

    /// The fields of a `job-ref-receipt-v1` over a submission carrying `V` values.
    #[derive(Debug)]
    pub struct BlobRefReceiptValueInput<'a, V = PackedValue> {
        pub decision: &'a str,
        pub submission: &'a BlobRefSubmission<V>,
        pub status_refs: &'a [String],
        pub verify_refs: &'a [String],
        pub fetch_refs: &'a [String],
        pub pin_refs: &'a [String],
        pub cleanup_refs: &'a [String],
        pub output_manifest_ref: Option<&'a str>,
        pub output_put_ref: Option<&'a str>,
        pub diagnostics: &'a [String],
        pub checks: &'a [(&'a str, &'a str)],
    }

    /// What a blob-ref job submission admits before any content is fetched.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Preflight {
        pub has_policy: bool,
        pub has_provenance: bool,
        pub has_effect_manifest: bool,
        pub has_supported_output_mode: bool,
        pub has_supported_handler: bool,
    }

    /// The fields of a `job-sync-plan-v1`: the admitted request with its explicit
    /// dependency-closure roots, closure, and the closure refs the target lacks.
    #[derive(Debug)]
    pub struct SyncPlanValueInput<'a, V = PackedValue> {
        pub request: &'a SyncRequest<V>,
        pub root_refs: &'a [String],
        pub closure_refs: &'a [String],
        pub missing_refs: &'a [String],
    }

    /// The fields of a loopback `job-sync-receipt-v1` for the plan `plan_ref` over `request`.
    #[derive(Debug)]
    pub struct SyncReceiptValueInput<'a, V = PackedValue> {
        pub request: &'a SyncRequest<V>,
        pub plan_ref: &'a str,
        pub closure_refs: &'a [String],
        pub decision: &'a str,
        pub installed_refs: &'a [String],
        pub already_present_refs: &'a [String],
        pub provenance_receipt_refs: &'a [String],
        pub diagnostics: &'a [String],
    }
}

pub use self::forms::*;

/// `Clone` and `Copy` for inputs that only borrow, whatever value type the borrowed records carry
/// (a derive would require the value type itself to be `Copy`).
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
    AdmissionReceiptValueInput,
    AdmissionPlanRecordInput,
    ExecutionReceiptValueInput,
    BlobRefReceiptValueInput,
    SyncPlanValueInput,
    SyncReceiptValueInput,
);
