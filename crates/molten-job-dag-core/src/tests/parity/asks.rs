//! Sync, admission and execution requests, content refs, the blob-ref submission, builtin stage
//! operations, and local refs.

use super::*;

const BUILTIN_OPERATIONS: [&str; 14] = [
    "source",
    "materialize",
    "identity",
    "wrap",
    "tag-record",
    "project-field",
    "keep-all",
    "drop-all",
    "equals",
    "match-record",
    "count",
    "sum-u64",
    "sum-integers",
    "concat-lists",
];

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
fn requests_match_base() {
    let flow = flow();
    pin("sync_request.value", &canonical_hash(&flow.sync_value));
    let sync = parse_job_sync_request_value(&flow.sync_value).expect("sync request");
    pin("sync_request.request_ref", &sync.request_ref);
    pin("admission_request.request_ref", &flow.admission_request.request_ref);
    pin("execution_request.request_ref", &flow.execution.request_ref);
    pin("execution_request.value", &canonical_hash(&flow.execution_value));
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
fn content_refs_and_submission_match_base() {
    let executable_value = job_content_ref_value(&executable()).expect("executable content ref");
    pin("content_ref.executable", &canonical_hash(&executable_value));
    let input_value = job_content_ref_value(&input_content()).expect("input content ref");
    pin("content_ref.input_with_schema", &canonical_hash(&input_value));
    let (value, parsed) = submission();
    pin("ref_submission.value", &canonical_hash(&value));
    pin("ref_submission.submission_ref", &parsed.submission_ref);
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
fn builtin_operations_and_local_refs_match_base() {
    for operation in BUILTIN_OPERATIONS {
        let reference = builtin_stage_operation_ref(operation).expect("builtin operation ref");
        pin(&format!("builtin_op.{operation}"), &reference);
    }
    pin("local_ref.parity", &local_ref("parity-kind", "parity-label"));
}
