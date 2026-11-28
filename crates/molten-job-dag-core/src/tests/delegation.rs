//! Worker delegation records: request, assignment, status, result and receipt; the schedule
//! receipt and replay tests live in `timetable`.
// r[verify molten.job_dag.no_std_job_dag_kernel]

mod timetable;

use molten_preserves_core::build::*;

use super::*;
use crate::codec::*;
use crate::delegation::*;

const REQUEST_ARITY: u64 = 13;
const ASSIGNMENT_ARITY: u64 = 10;
const STATUS_ARITY: u64 = 11;
const RESULT_ARITY: u64 = 12;
const RECEIPT_ARITY: u64 = 13;
const REQUEST_CHECKS: usize = 12;
const RESULT_CHECKS: usize = 11;

fn test_ref(label: &str) -> String {
    canonical_hash(&string(label))
}

fn refusal<T: core::fmt::Debug>(outcome: crate::denial::Result<T>) -> String {
    outcome.expect_err("refused").to_string()
}

fn to_unit(_value: PackedValue) -> Result<(), ()> {
    Ok(())
}

fn with_field(value: &PackedValue, label: &str, arity: u64, index: usize, field: PackedValue) -> PackedValue {
    let mut fields = value.symbol_record_fields(label, arity).expect("record").to_vec();
    fields[index] = field;
    record(label, fields)
}

fn field(value: &PackedValue, label: &str, arity: u64, index: usize) -> PackedValue {
    value.symbol_record_fields(label, arity).expect("record")[index].clone()
}

struct RequestParts {
    refs: [String; 4],
    stage_ids: Vec<String>,
    authority: Vec<String>,
    none: Vec<String>,
}

impl RequestParts {
    fn new() -> Self {
        Self {
            refs: [
                test_ref("job"),
                test_ref("sync"),
                test_ref("admission"),
                test_ref("execution-request"),
            ],
            stage_ids: vec!["source".to_string(), "map".to_string()],
            authority: vec![
                test_ref("authority-b"),
                test_ref("authority-a"),
                test_ref("authority-b"),
            ],
            none: Vec::new(),
        }
    }

    fn input(&self) -> JobWorkerRequestValueInput<'_> {
        JobWorkerRequestValueInput {
            job_ref: &self.refs[0],
            target_peer: "peer:target",
            stage_ids: &self.stage_ids,
            sync_ref: &self.refs[1],
            admission_ref: &self.refs[2],
            execution_request_ref: &self.refs[3],
            authority_refs: &self.authority,
            resource_refs: &self.none,
            peer_bootstrap_refs: &self.none,
            node_identity_refs: &self.none,
            evidence_refs: &self.authority,
        }
    }
}

fn worker_request() -> JobWorkerRequest {
    let value = job_worker_request_value(RequestParts::new().input()).expect("request value");
    parse_job_worker_request_value(&value, &CanonicalOrder).expect("request")
}

#[test]
fn request_round_trips_and_refuses_bad_fields() {
    let parts = RequestParts::new();
    let value = job_worker_request_value(parts.input()).expect("request value");
    let request = parse_job_worker_request_value(&value, &CanonicalOrder).expect("request");
    assert_eq!(request.request_ref, canonical_hash(&value));
    assert_eq!(request.stage_ids, parts.stage_ids);
    let mut authority = vec![test_ref("authority-a"), test_ref("authority-b")];
    authority.sort();
    assert_eq!(request.authority_refs, authority);
    assert_eq!(request.clone().map_values(&mut |value| Ok::<_, ()>(value)), Ok(request.clone()));
    assert_eq!(parse_job_worker_request_value(&request.value, &CanonicalOrder), Ok(request));
    let bad_stages = vec!["bad stage".to_string()];
    let bad_input = JobWorkerRequestValueInput {
        stage_ids: &bad_stages,
        ..parts.input()
    };
    let expected = "job node id bad stage must use ascii alphanumeric, '-', '_' or '.'";
    assert_eq!(refusal(job_worker_request_value(bad_input)), expected);
    let empty_peer = JobWorkerRequestValueInput {
        target_peer: "",
        ..parts.input()
    };
    assert_eq!(refusal(job_worker_request_value(empty_peer)), "job worker target peer cannot be empty");
}

#[test]
fn request_parser_refuses_ambient_tokens_schema_and_missing_checks() {
    let value = job_worker_request_value(RequestParts::new().input()).expect("request value");
    let peer = record("target-peer", vec![symbol("host-path")]);
    let ambient = with_field(&value, "job-worker-request-v1", REQUEST_ARITY, 2, peer);
    let expected = "job worker request contains mobile/ambient token host-path";
    assert_eq!(refusal(parse_job_worker_request_value(&ambient, &CanonicalOrder)), expected);
    let short = record("job-worker-request-v1", vec![symbol("command")]);
    let expected = "job worker request contains mobile/ambient token command";
    assert_eq!(refusal(parse_job_worker_request_value(&short, &CanonicalOrder)), expected);
    let wrong_label = record("job-worker-result-v1", Vec::new());
    let wrong_label = refusal(parse_job_worker_request_value(&wrong_label, &CanonicalOrder));
    assert_eq!(wrong_label, "expected <job-worker-request-v1 ...>");
    let schema = with_field(&value, "job-worker-request-v1", REQUEST_ARITY, 0, string("other"));
    let expected = "unsupported job worker request schema other; expected molten.job-dag.worker-request.v1";
    assert_eq!(refusal(parse_job_worker_request_value(&schema, &CanonicalOrder)), expected);
    let partial = passing_checks(&[
        "target-admission-required",
        "loopback-execution-required",
        "target-state-only",
    ]);
    let missing = with_field(&value, "job-worker-request-v1", REQUEST_ARITY, REQUEST_CHECKS, partial);
    let expected = "job worker request missing remote-dataspace-carrier check";
    assert_eq!(refusal(parse_job_worker_request_value(&missing, &CanonicalOrder)), expected);
}

#[test]
fn assignment_and_status_bind_the_delivery() {
    let request = worker_request();
    let (envelope_ref, operation_ref) = (test_ref("envelope"), test_ref("operation"));
    let binding = DeliveryBinding {
        from_peer: "peer:coordinator",
        envelope_ref: &envelope_ref,
        operation_ref: &operation_ref,
    };
    let assignment = job_worker_assignment_value(&request, binding);
    let from_peer = record("from-peer", vec![string("peer:coordinator")]);
    assert_eq!(field(&assignment, "job-worker-assignment-v1", ASSIGNMENT_ARITY, 5), from_peer);
    let moved = DeliveryBinding {
        operation_ref: &envelope_ref,
        ..binding
    };
    assert_ne!(canonical_hash(&assignment), canonical_hash(&job_worker_assignment_value(&request, moved)));
    let status = WorkerStatusValueInput {
        request: &request,
        delivery: binding,
        state: "running",
        execution_receipt_ref: None,
        diagnostics: &[],
        checks: &[("worker-admitted", "pass")],
    };
    let value = job_worker_status_value(status).expect("status");
    let mut refs = vec![request.request_ref.clone(), envelope_ref.clone(), operation_ref.clone()];
    refs.sort();
    let bound = record("refs", vec![refs_sequence(&refs)]);
    assert_eq!(field(&value, "job-worker-status-v1", STATUS_ARITY, 9), bound);
    let unit_request = request.clone().map_values(&mut to_unit).expect("unit request");
    let unit_status = WorkerStatusValueInput {
        request: &unit_request,
        delivery: binding,
        state: "running",
        execution_receipt_ref: None,
        diagnostics: &[],
        checks: &[("worker-admitted", "pass")],
    };
    assert_eq!(job_worker_status_value(unit_status), Ok(value));
    let unknown = WorkerStatusValueInput {
        state: "paused",
        ..status
    };
    assert_eq!(refusal(job_worker_status_value(unknown)), "unsupported job worker state paused");
}

fn result_for(request: &JobWorkerRequest, outputs: &[String]) -> JobWorkerResult {
    let receipts = worker_stage_receipts(&request.stage_ids, &[test_ref("s1"), test_ref("s2"), test_ref("s3")]);
    let stage_receipts = receipts.expect("stage receipts");
    let delivery_log_ref = test_ref("delivery-log");
    let input = WorkerResultValueInput {
        decision: "pass",
        request,
        execution_receipt_ref: None,
        output_refs: outputs,
        stage_receipt_refs: &stage_receipts,
        resource_receipt_refs: &[],
        delivery_log_ref: Some(&delivery_log_ref),
        diagnostics: &[],
        checks: &[("worker-ran", "pass")],
    };
    parse_job_worker_result_value(&job_worker_result_value(input).expect("result value")).expect("result")
}

#[test]
fn result_round_trips_and_refuses_bad_decision_and_refs() {
    let request = worker_request();
    let outputs = vec![test_ref("output")];
    let result = result_for(&request, &outputs);
    let paired = vec![
        ("source".to_string(), test_ref("s1")),
        ("map".to_string(), test_ref("s2")),
    ];
    assert_eq!(result.stage_receipt_refs, paired);
    assert_eq!(result.checks, vec!["worker-ran".to_string(), "canonical-result".to_string()]);
    assert_eq!(result.output_refs, outputs);
    let bad_stage = refusal(worker_stage_receipts(&request.stage_ids, &["blake3:zz".to_string()]));
    assert!(
        bad_stage.starts_with("job worker stage receipt ref must be a canonical blake3 content ref"),
        "{bad_stage}"
    );
    let input = WorkerResultValueInput {
        decision: "maybe",
        request: &request,
        execution_receipt_ref: None,
        output_refs: &outputs,
        stage_receipt_refs: &[],
        resource_receipt_refs: &[],
        delivery_log_ref: None,
        diagnostics: &[],
        checks: &[],
    };
    assert_eq!(refusal(job_worker_result_value(input)), "unsupported job worker decision maybe");
    let malformed = vec!["output".to_string()];
    let malformed_input = WorkerResultValueInput {
        decision: "pass",
        output_refs: &malformed,
        ..input
    };
    let bad_output = refusal(job_worker_result_value(malformed_input));
    assert!(
        bad_output.starts_with("job worker output ref must be a canonical blake3 content ref"),
        "{bad_output}"
    );
    let unchecked = with_field(&result.value, "job-worker-result-v1", RESULT_ARITY, RESULT_CHECKS, passing_checks(&[]));
    let expected = "job worker result missing canonical-result check";
    assert_eq!(refusal(parse_job_worker_result_value(&unchecked)), expected);
}

#[test]
fn receipt_round_trips_and_refuses_bad_decision_operation_and_refs() {
    let request = worker_request();
    let (assignment_ref, result_ref) = (test_ref("assignment"), test_ref("result"));
    let input = WorkerReceiptValueInput {
        decision: "non-replayable",
        request: Some(&request),
        assignment_ref: &assignment_ref,
        status_refs: &[],
        result_ref: &result_ref,
        execution_receipt_ref: None,
        delivery_log_ref: None,
        diagnostics: &[],
        checks: &[],
    };
    let receipt = parse_job_worker_receipt_value(&job_worker_receipt_value(input).expect("receipt")).expect("parse");
    assert_eq!(receipt.request_ref.as_deref(), Some(request.request_ref.as_str()));
    let anonymous = job_worker_receipt_value(WorkerReceiptValueInput { request: None, ..input }).expect("receipt");
    assert_eq!(parse_job_worker_receipt_value(&anonymous).expect("parse").job_ref, None);
    let bad_decision = WorkerReceiptValueInput {
        decision: "accept",
        ..input
    };
    assert_eq!(refusal(job_worker_receipt_value(bad_decision)), "unsupported job worker decision accept");
    let bad_assignment = refusal(job_worker_receipt_value(WorkerReceiptValueInput {
        assignment_ref: "x",
        ..input
    }));
    assert!(
        bad_assignment.starts_with("job worker assignment ref must be a canonical blake3"),
        "{bad_assignment}"
    );
    let plan = record("operation", vec![string("plan")]);
    let operation = with_field(&receipt.value, "job-worker-receipt-v1", RECEIPT_ARITY, 1, plan);
    let expected = "unsupported job worker receipt operation plan";
    assert_eq!(refusal(parse_job_worker_receipt_value(&operation)), expected);
}
