//! Local worker schedule receipts and their replay against the request and result.
// r[verify molten.job_dag.no_std_job_dag_kernel]

use super::*;

const SCHEDULE_ARITY: u64 = 20;
const SCHEDULE_REFS: usize = 18;
const SCHEDULE_CHECKS: usize = 19;

fn schedule_input<'a>(
    request: &'a JobWorkerRequest,
    result_ref: Option<&'a str>,
    refs: &'a [String],
) -> JobWorkerScheduleReceiptValueInput<'a> {
    JobWorkerScheduleReceiptValueInput {
        operation: "worker-schedule-local",
        decision: "pass",
        job_ref: &request.job_ref,
        request_ref: &request.request_ref,
        queue_key: "queue:worker",
        lease_key: "lock:worker",
        worker_session: "worker-1",
        coordination_report_ref: &refs[0],
        enqueue_receipt_ref: Some(&refs[1]),
        enqueue_duplicate_receipt_ref: None,
        dequeue_receipt_ref: None,
        lease_receipt_ref: None,
        release_receipt_ref: None,
        token_ref: Some(&refs[2]),
        worker_receipt_ref: None,
        result_ref,
        diagnostics: &[],
        refs: &refs[1..],
        checks: &[("worker-result-bound", "pass")],
    }
}

fn schedule_refs() -> Vec<String> {
    vec![test_ref("coordination"), test_ref("enqueue"), test_ref("token")]
}

fn schedule_field(value: &PackedValue, index: usize) -> PackedValue {
    field(value, "job-worker-schedule-receipt-v1", SCHEDULE_ARITY, index)
}

fn lease_checks(lease: &str) -> PackedValue {
    checks_value(&[
        ("worker-result-bound", "pass"),
        ("coordination-queue-bound", "pass"),
        ("coordination-lease-bound", lease),
        ("transport-is-not-authority", "pass"),
        ("canonical-receipt", "pass"),
    ])
}

#[test]
fn schedule_receipt_binds_refs_and_lease_check() {
    let request = worker_request();
    let refs = schedule_refs();
    let value = job_worker_schedule_receipt_value(schedule_input(&request, None, &refs)).expect("schedule");
    let mut bound = vec![request.job_ref.clone(), request.request_ref.clone()];
    bound.extend(refs.iter().cloned());
    bound.sort();
    assert_eq!(schedule_field(&value, SCHEDULE_REFS), record("refs", vec![refs_sequence(&bound)]));
    assert_eq!(schedule_field(&value, SCHEDULE_CHECKS), lease_checks("pass"));
    let untokened = JobWorkerScheduleReceiptValueInput {
        token_ref: None,
        ..schedule_input(&request, None, &refs)
    };
    let untokened = job_worker_schedule_receipt_value(untokened).expect("schedule");
    assert_eq!(schedule_field(&untokened, SCHEDULE_CHECKS), lease_checks("fail"));
    let parsed = parse_job_worker_schedule_receipt_value(&value).expect("parse");
    assert_eq!(parsed.token_ref.as_deref(), Some(refs[2].as_str()));
    assert_eq!(parsed.refs, bound);
    let lease = JobWorkerScheduleReceiptValueInput {
        lease_receipt_ref: Some("lease"),
        ..schedule_input(&request, None, &refs)
    };
    let bad_lease = refusal(job_worker_schedule_receipt_value(lease));
    assert!(
        bad_lease.starts_with("job worker schedule lease receipt ref must be a canonical blake3"),
        "{bad_lease}"
    );
    let decision = JobWorkerScheduleReceiptValueInput {
        decision: "non-replayable",
        ..schedule_input(&request, None, &refs)
    };
    let expected = "unsupported job receipt decision non-replayable";
    assert_eq!(refusal(job_worker_schedule_receipt_value(decision)), expected);
}

#[test]
fn schedule_receipt_parser_refuses_wrong_operation() {
    let request = worker_request();
    let refs = schedule_refs();
    let remote = JobWorkerScheduleReceiptValueInput {
        operation: "worker-schedule-remote",
        ..schedule_input(&request, None, &refs)
    };
    let value = job_worker_schedule_receipt_value(remote).expect("schedule");
    let expected = "unsupported job worker schedule operation worker-schedule-remote";
    assert_eq!(refusal(parse_job_worker_schedule_receipt_value(&value)), expected);
}

fn first_denial(input: JobWorkerScheduleReplayInput<'_>) -> String {
    let report = validate_worker_schedule_replay(input).expect("replay");
    assert_eq!(report.decision, "deny");
    report.diagnostics.first().cloned().expect("diagnostic")
}

#[test]
fn schedule_replay_passes_when_bound() {
    let request = worker_request();
    let outputs = vec![test_ref("output")];
    let result = result_for(&request, &outputs);
    let refs = schedule_refs();
    let schedule_value = job_worker_schedule_receipt_value(schedule_input(&request, Some(&result.result_ref), &refs));
    let schedule = parse_job_worker_schedule_receipt_value(&schedule_value.expect("schedule")).expect("parse");
    let input = JobWorkerScheduleReplayInput {
        schedule: &schedule,
        request: &request,
        result: Some(&result),
        expected_stage_order: &request.stage_ids,
        expected_output_refs: &outputs,
        expected_diagnostics: &[],
    };
    let pass = validate_worker_schedule_replay(input).expect("replay");
    assert_eq!(pass.decision, "pass");
    assert_eq!(pass.completed_indices, vec![0, 1]);
    assert_eq!(pass.replay_ref, canonical_hash(&pass.value));
    let unit_schedule = schedule.clone().map_values(&mut to_unit).expect("unit schedule");
    let unit_request = request.clone().map_values(&mut to_unit).expect("unit request");
    let unit_result = result.clone().map_values(&mut to_unit).expect("unit result");
    let unit_input = JobWorkerScheduleReplayInput {
        schedule: &unit_schedule,
        request: &unit_request,
        result: Some(&unit_result),
        expected_stage_order: &request.stage_ids,
        expected_output_refs: &outputs,
        expected_diagnostics: &[],
    };
    assert_eq!(validate_worker_schedule_replay(unit_input), Ok(pass));
}

/// A parsed local schedule receipt that binds `request` and `result`.
fn bound_schedule(request: &JobWorkerRequest, result: &JobWorkerResult) -> JobWorkerScheduleReceipt {
    let refs = schedule_refs();
    let schedule_value = job_worker_schedule_receipt_value(schedule_input(request, Some(&result.result_ref), &refs));
    parse_job_worker_schedule_receipt_value(&schedule_value.expect("schedule")).expect("parse")
}

#[test]
fn schedule_replay_denies_identity_mismatches() {
    let request = worker_request();
    let outputs = vec![test_ref("output")];
    let result = result_for(&request, &outputs);
    let schedule = bound_schedule(&request, &result);
    let pass = JobWorkerScheduleReplayInput {
        schedule: &schedule,
        request: &request,
        result: Some(&result),
        expected_stage_order: &request.stage_ids,
        expected_output_refs: &outputs,
        expected_diagnostics: &[],
    };
    let other_job = JobWorkerRequest {
        job_ref: test_ref("other-job"),
        ..request.clone()
    };
    let denial = first_denial(JobWorkerScheduleReplayInput {
        request: &other_job,
        ..pass
    });
    assert_eq!(denial, "job worker schedule job ref does not match request");
    let other_request = JobWorkerRequest {
        request_ref: test_ref("other-request"),
        ..request.clone()
    };
    let denial = first_denial(JobWorkerScheduleReplayInput {
        request: &other_request,
        ..pass
    });
    assert_eq!(denial, "job worker schedule request ref does not match request");
    let noted = vec!["retried".to_string()];
    let denial = first_denial(JobWorkerScheduleReplayInput {
        expected_diagnostics: &noted,
        ..pass
    });
    assert_eq!(denial, "job worker schedule diagnostics diverge from replay expectation");
    let other_result = JobWorkerResult {
        result_ref: test_ref("other-result"),
        ..result.clone()
    };
    let denial = first_denial(JobWorkerScheduleReplayInput {
        result: Some(&other_result),
        ..pass
    });
    assert_eq!(denial, "job worker schedule result ref does not match worker result");
}

#[test]
fn schedule_replay_denies_expectation_mismatches() {
    let request = worker_request();
    let outputs = vec![test_ref("output")];
    let result = result_for(&request, &outputs);
    let schedule = bound_schedule(&request, &result);
    let pass = JobWorkerScheduleReplayInput {
        schedule: &schedule,
        request: &request,
        result: Some(&result),
        expected_stage_order: &request.stage_ids,
        expected_output_refs: &outputs,
        expected_diagnostics: &[],
    };
    let reversed: Vec<String> = request.stage_ids.iter().rev().cloned().collect();
    let denial = first_denial(JobWorkerScheduleReplayInput {
        expected_stage_order: &reversed,
        ..pass
    });
    assert_eq!(denial, "job worker schedule stage order does not match replay expectation");
    let other_outputs = vec![test_ref("other-output")];
    let denial = first_denial(JobWorkerScheduleReplayInput {
        expected_output_refs: &other_outputs,
        ..pass
    });
    assert_eq!(denial, "job worker schedule output refs do not match replay expectation");
    let unfinished = validate_worker_schedule_replay(JobWorkerScheduleReplayInput { result: None, ..pass });
    let unfinished = unfinished.expect("replay");
    let expected = vec!["passing job worker schedule replay requires worker result".to_string()];
    assert_eq!((unfinished.decision.as_str(), unfinished.diagnostics), ("deny", expected));
    assert!(unfinished.completed_indices.is_empty());
    let malformed = vec!["output".to_string()];
    let refused = refusal(validate_worker_schedule_replay(JobWorkerScheduleReplayInput {
        expected_output_refs: &malformed,
        ..pass
    }));
    assert!(refused.starts_with("job worker replay expected output ref must be a canonical blake3"), "{refused}");
}
