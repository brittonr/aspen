//! Recorded worker deliveries: the replayable loopback run, the diagnostic-only live run, request
//! identity, and schedule replay binding.

use super::*;

#[test]
fn iroh_worker_recorded_loopback_executes_and_imports_results() {
    let fixture = worker_fixture("job-worker-pass");
    let worker = execute_worker_delivery(JobWorkerExecuteInput {
        target_registry: &fixture.target,
        storage_root: &fixture.root.join("worker-storage"),
        cache_root: &fixture.root.join("worker-cache"),
        chunk_root: &fixture.root.join("worker-chunks"),
        delivery: &fixture.delivery,
        delivery_log: Some(&fixture.delivery_log),
        admission_receipt_value: &fixture.admission.receipt_value,
        execution_request_value: &fixture.execution_request,
        ledger_root: Some(&fixture.ledger),
    })
    .expect("worker execute");
    assert_eq!(worker.result.decision, "pass", "{:?}", worker.result.diagnostics);
    assert!(worker.execution.as_ref().expect("execution").run.is_some());
    let source_run = run_job_dag(
        &read_job_dag(&fixture.source, &fixture.installed_job.job_ref).expect("source job"),
        &JobRunOptions {
            registry_root: &fixture.source,
            storage_root: &fixture.root.join("source-storage"),
            cache_root: &fixture.root.join("source-cache"),
            chunk_root: &fixture.root.join("source-chunks"),
            ledger_root: None,
            output_request: None,
        },
    )
    .expect("source equivalent run");
    assert_eq!(
        worker.execution.as_ref().expect("execution").run.as_ref().expect("run").output_value,
        source_run.output_value
    );
    assert_eq!(crate::ledger::artifact_kind(&fixture.worker_request), "job-worker-request");
    assert_eq!(crate::ledger::artifact_kind(&worker.result.value), "job-worker-result");
    assert_eq!(crate::ledger::artifact_kind(&worker.receipt_value), "job-worker-receipt");
    let kinds = crate::ledger::list_artifacts(&fixture.ledger)
        .expect("worker ledger")
        .into_iter()
        .map(|entry| entry.artifact_kind)
        .collect::<OrderedSet<_>>();
    assert!(kinds.contains("job-worker-assignment"));
    assert!(kinds.contains("job-worker-status"));
    assert!(kinds.contains("job-worker-result"));
    assert!(kinds.contains("job-worker-receipt"));
    let receipt_text = crate::preserves_rail::to_text(&worker.receipt_value).expect("worker receipt text");
    let result_text = crate::preserves_rail::to_text(&worker.result.value).expect("worker result text");
    assert!(receipt_text.contains("transport-is-not-authority"));
    assert!(receipt_text.contains("recorded-delivery-log"));
    assert!(result_text.contains(&fixture.sync_ref));
    assert!(result_text.contains(&fixture.execution_request_ref));
}

#[test]
fn live_unrecorded_worker_run_is_diagnostic_only() {
    let fixture = worker_fixture("job-worker-live");
    let live = live_unrecorded_worker_result(JobWorkerExecuteInput {
        target_registry: &fixture.target,
        storage_root: &fixture.root.join("live-storage"),
        cache_root: &fixture.root.join("live-cache"),
        chunk_root: &fixture.root.join("live-chunks"),
        delivery: &fixture.delivery,
        delivery_log: Some(&fixture.delivery_log),
        admission_receipt_value: &fixture.admission.receipt_value,
        execution_request_value: &fixture.execution_request,
        ledger_root: None,
    })
    .expect("live diagnostic worker");
    assert_eq!(live.result.decision, "non-replayable", "{:?}", live.result.diagnostics);
    assert!(live.execution.as_ref().is_some_and(|execution| execution.decision == "pass"));
    assert!(live.result.diagnostics.iter().any(|diagnostic| diagnostic.contains("delivery log")));
}

#[hegel::test(test_cases = 4)]
fn hegel_worker_request_identity_recorded_replay_and_no_source_state(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(10_000));
    let job_ref = test_ref(&format!("worker-job-{salt}"));
    let sync_ref = test_ref(&format!("worker-sync-{salt}"));
    let admission_ref = test_ref(&format!("worker-admission-{salt}"));
    let execution_request_ref = test_ref(&format!("worker-exec-{salt}"));
    let authority_ref = test_ref(&format!("worker-authority-{salt}"));
    let resource_ref = test_ref(&format!("worker-resource-{salt}"));
    let peer_bootstrap_ref = test_ref(&format!("worker-bootstrap-{salt}"));
    let identity_ref = test_ref(&format!("worker-node-{salt}"));
    let evidence = vec![sync_ref.clone(), admission_ref.clone(), execution_request_ref.clone()];
    let first = job_worker_request_value(JobWorkerRequestValueInput {
        job_ref: &job_ref,
        target_peer: "peer:b",
        stage_ids: &["stage".to_string()],
        sync_ref: &sync_ref,
        admission_ref: &admission_ref,
        execution_request_ref: &execution_request_ref,
        authority_refs: std::slice::from_ref(&authority_ref),
        resource_refs: std::slice::from_ref(&resource_ref),
        peer_bootstrap_refs: std::slice::from_ref(&peer_bootstrap_ref),
        node_identity_refs: std::slice::from_ref(&identity_ref),
        evidence_refs: &evidence,
    })
    .expect("first request");
    let second = crate::preserves_rail::parse_text(&crate::preserves_rail::to_text(&first).expect("request text"))
        .expect("reparse request");
    let parsed = parse_job_worker_request_value(&second).expect("parse worker request");
    assert_eq!(crate::preserves_rail::canonical_hash(&first).expect("first ref"), parsed.request_ref);
    let request_text = crate::preserves_rail::to_text(&first).expect("worker request text");
    assert!(!request_text.contains("source-registry"));
    assert!(request_text.contains("target-state-only"));
    assert!(request_text.contains(&sync_ref));
}

#[test]
fn job_worker_schedule_replay_binds_stage_order_outputs_and_request() {
    // r[verify molten.job_dag_state_machine_proof.worker_schedule_replay]
    let fixture = worker_fixture("job-worker-schedule-replay-proof");
    let worker = execute_worker_delivery(JobWorkerExecuteInput {
        target_registry: &fixture.target,
        storage_root: &fixture.root.join("schedule-replay-storage"),
        cache_root: &fixture.root.join("schedule-replay-cache"),
        chunk_root: &fixture.root.join("schedule-replay-chunks"),
        delivery: &fixture.delivery,
        delivery_log: Some(&fixture.delivery_log),
        admission_receipt_value: &fixture.admission.receipt_value,
        execution_request_value: &fixture.execution_request,
        ledger_root: Some(&fixture.ledger),
    })
    .expect("worker execution");
    assert_eq!(worker.result.decision, JOB_DECISION_PASS, "{:?}", worker.result.diagnostics);
    let request = parse_job_worker_request_value(&fixture.worker_request).expect("worker request");
    let schedule = local_schedule_receipt(&fixture, &request, &worker);
    let empty_diagnostics = Vec::<String>::new();

    let pass_input = JobWorkerScheduleReplayInput {
        schedule: &schedule,
        request: &request,
        result: Some(&worker.result),
        expected_stage_order: &fixture.admission.plan.stage_order,
        expected_output_refs: &worker.result.output_refs,
        expected_diagnostics: &empty_diagnostics,
    };
    // The kernel's replay input is not `Copy`; its fields are, so each case copies them.
    let pass =
        validate_worker_schedule_replay(JobWorkerScheduleReplayInput { ..pass_input }).expect("schedule replay pass");
    assert_eq!(pass.decision, JOB_DECISION_PASS);
    assert_eq!(pass.completed_indices.len(), fixture.admission.plan.stage_order.len());

    let mut reordered = fixture.admission.plan.stage_order.clone();
    reordered.reverse();
    assert_replay_denied(
        JobWorkerScheduleReplayInput {
            expected_stage_order: &reordered,
            ..pass_input
        },
        "stage order",
    );

    let wrong_outputs = vec![test_ref("wrong-worker-output")];
    assert_replay_denied(
        JobWorkerScheduleReplayInput {
            expected_output_refs: &wrong_outputs,
            ..pass_input
        },
        "output refs",
    );

    let mut stale_request = request.clone();
    stale_request.request_ref = test_ref("stale-worker-request");
    assert_replay_denied(
        JobWorkerScheduleReplayInput {
            request: &stale_request,
            ..pass_input
        },
        "request ref",
    );
}

/// A passing local worker schedule receipt that binds the worker receipt, result, outputs, and
/// stage receipts.
fn local_schedule_receipt(
    fixture: &WorkerFixture,
    request: &JobWorkerRequest,
    worker: &JobWorkerExecution,
) -> JobWorkerScheduleReceipt {
    let mut refs = fixture.evidence_refs.clone();
    refs.push(worker.receipt_ref.clone());
    refs.push(worker.result.result_ref.clone());
    refs.extend(worker.result.output_refs.iter().cloned());
    for (_, receipt_ref) in &worker.result.stage_receipt_refs {
        refs.push(receipt_ref.clone());
    }
    let no_diagnostics = Vec::<String>::new();
    let schedule_value = job_worker_schedule_receipt_value(JobWorkerScheduleReceiptValueInput {
        operation: "worker-schedule-local",
        decision: JOB_DECISION_PASS,
        job_ref: &fixture.installed_job.job_ref,
        request_ref: &request.request_ref,
        queue_key: "queue:job-worker-proof",
        lease_key: "lock:job-worker-proof",
        worker_session: "worker-proof",
        coordination_report_ref: &test_ref("schedule-coordination-report"),
        enqueue_receipt_ref: Some(&test_ref("schedule-enqueue")),
        enqueue_duplicate_receipt_ref: Some(&test_ref("schedule-enqueue-duplicate")),
        dequeue_receipt_ref: Some(&test_ref("schedule-dequeue")),
        lease_receipt_ref: Some(&test_ref("schedule-lease")),
        release_receipt_ref: Some(&test_ref("schedule-release")),
        token_ref: Some(&test_ref("schedule-token")),
        worker_receipt_ref: Some(&worker.receipt_ref),
        result_ref: Some(&worker.result.result_ref),
        diagnostics: &no_diagnostics,
        refs: &refs,
        checks: &[("worker-result-bound", "pass")],
    })
    .expect("schedule receipt value");
    parse_job_worker_schedule_receipt_value(&schedule_value).expect("schedule receipt")
}

fn assert_replay_denied(input: JobWorkerScheduleReplayInput<'_>, expected_diagnostic: &str) {
    let report = validate_worker_schedule_replay(input).expect("replay report");
    assert_eq!(report.decision, JOB_DECISION_DENY);
    assert!(
        report.diagnostics.iter().any(|diagnostic| diagnostic.contains(expected_diagnostic)),
        "{expected_diagnostic}"
    );
}
