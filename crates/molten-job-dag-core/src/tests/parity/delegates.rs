//! Worker request, assignment, status, result, receipt, schedule receipt and schedule replay.
//!
//! The delivery is the capture's remote-dataspace envelope, entered as its literal bound refs.

use super::*;

/// `from_peer`, `envelope_ref` and `operation_ref` of the capture's worker delivery envelope.
const DELIVERY: DeliveryBinding<'static> = DeliveryBinding {
    from_peer: "peer:parity-source",
    envelope_ref: "blake3:938cde7cf4af0bcd635ee76ba337bcf285876746fd57a82c11a80985b32bc903",
    operation_ref: "blake3:4bf6af13773e43673c7898a51158fb3b0e0ee0820c8eff822b0dd10cbf4b02dd",
};

fn request(flow: &Flow) -> WorkerRequest {
    let value = worker_request_value(WorkerRequestValueInput {
        job_ref: &flow.dag.job_ref,
        target_peer: "peer:parity",
        stage_ids: &ids(&["source", "map"]),
        sync_ref: &r("parity-sync-receipt"),
        admission_ref: &flow.admission.receipt_ref,
        execution_request_ref: &flow.execution.request_ref,
        authority_refs: &[r("parity-worker-authority")],
        resource_refs: &[r("parity-resource-a")],
        peer_bootstrap_refs: &[r("parity-peer-bootstrap")],
        node_identity_refs: &[r("parity-node-identity")],
        evidence_refs: &[r("parity-sync-receipt"), flow.admission.receipt_ref.clone()],
    })
    .expect("worker request value");
    parse_worker_request_value(&value, &CanonicalOrder).expect("worker request")
}

fn status(request: &WorkerRequest, state: &str, execution_receipt_ref: Option<&str>) -> String {
    let checks: &[(&str, &str)] = if execution_receipt_ref.is_some() {
        &[("execution-pass", "pass")]
    } else {
        &[("delivery-received", "pass")]
    };
    let value = worker_status_value(WorkerStatusValueInput {
        request,
        delivery: DELIVERY,
        state,
        execution_receipt_ref,
        diagnostics: &[],
        checks,
    })
    .expect("worker status");
    canonical_hash(&value)
}

fn result(request: &WorkerRequest, execution_receipt_ref: &str) -> WorkerResult {
    let stage_receipts = vec![
        ("source".to_string(), r("parity-worker-stage-source")),
        ("map".to_string(), r("parity-worker-stage-map")),
    ];
    let value = worker_result_value(WorkerResultValueInput {
        decision: "pass",
        request,
        execution_receipt_ref: Some(execution_receipt_ref),
        output_refs: &[r("parity-worker-output")],
        stage_receipt_refs: &stage_receipts,
        resource_receipt_refs: &[r("parity-worker-resource-receipt")],
        delivery_log_ref: Some(&r("parity-delivery-log")),
        diagnostics: &[],
        checks: &[("execution-pass", "pass")],
    })
    .expect("worker result value");
    parse_worker_result_value(&value).expect("worker result")
}

struct ScheduleRefs<'a> {
    receipt_ref: &'a str,
    result_ref: &'a str,
}

fn schedule(flow: &Flow, request: &WorkerRequest, refs_in: ScheduleRefs<'_>) -> WorkerScheduleReceipt {
    let refs = [r("parity-sync-receipt"), refs_in.result_ref.to_string()];
    let value = worker_schedule_receipt_value(WorkerScheduleReceiptValueInput {
        operation: "worker-schedule-local",
        decision: "pass",
        job_ref: &flow.dag.job_ref,
        request_ref: &request.request_ref,
        queue_key: "queue:parity",
        lease_key: "lock:parity",
        worker_session: "worker-parity",
        coordination_report_ref: &r("parity-coordination-report"),
        enqueue_receipt_ref: Some(&r("parity-enqueue")),
        enqueue_duplicate_receipt_ref: Some(&r("parity-enqueue-duplicate")),
        dequeue_receipt_ref: Some(&r("parity-dequeue")),
        lease_receipt_ref: Some(&r("parity-lease")),
        release_receipt_ref: Some(&r("parity-release")),
        token_ref: Some(&r("parity-token")),
        worker_receipt_ref: Some(refs_in.receipt_ref),
        result_ref: Some(refs_in.result_ref),
        diagnostics: &[],
        refs: &refs,
        checks: &[("worker-result-bound", "pass")],
    })
    .expect("schedule receipt value");
    let parsed = parse_worker_schedule_receipt_value(&value).expect("schedule receipt");
    assert_eq!(parsed.job_ref, flow.dag.job_ref);
    assert_eq!(parsed.request_ref, request.request_ref);
    parsed
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn worker_records_match_base() {
    let flow = flow();
    let request = request(&flow);
    pin(molten_preserves_core::view::FieldLabel("worker_request.request_ref"), &request.request_ref);
    let assignment = canonical_hash(&worker_assignment_value(&request, DELIVERY));
    pin(molten_preserves_core::view::FieldLabel("worker_assignment"), &assignment);
    let received = status(&request, "received", None);
    pin(molten_preserves_core::view::FieldLabel("worker_status.received"), &received);
    let execution_receipt_ref = r("parity-execution-receipt");
    let completed = status(&request, "completed", Some(&execution_receipt_ref));
    pin(molten_preserves_core::view::FieldLabel("worker_status.completed"), &completed);
    let result = result(&request, &execution_receipt_ref);
    pin(molten_preserves_core::view::FieldLabel("worker_result.result_ref"), &result.result_ref);
    let log_ref = r("parity-delivery-log");
    let pass = WorkerReceiptValueInput {
        decision: "pass",
        request: Some(&request),
        assignment_ref: &assignment,
        status_refs: &[received.clone(), completed],
        result_ref: &result.result_ref,
        execution_receipt_ref: Some(&execution_receipt_ref),
        delivery_log_ref: Some(&log_ref),
        diagnostics: &[],
        checks: &[("execution-pass", "pass")],
    };
    let receipt_ref = canonical_hash(&worker_receipt_value(pass).expect("worker receipt"));
    pin(molten_preserves_core::view::FieldLabel("worker_receipt.pass"), &receipt_ref);
    let denied = ids(&["parity worker denied"]);
    let deny = WorkerReceiptValueInput {
        decision: "deny",
        request: None,
        status_refs: core::slice::from_ref(&received),
        execution_receipt_ref: None,
        delivery_log_ref: None,
        diagnostics: &denied,
        checks: &[("execution-pass", "fail")],
        ..pass
    };
    pin(
        molten_preserves_core::view::FieldLabel("worker_receipt.deny_no_request"),
        &canonical_hash(&worker_receipt_value(deny).expect("deny receipt")),
    );
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn worker_schedule_and_replay_match_base() {
    let flow = flow();
    let request = request(&flow);
    let execution_receipt_ref = r("parity-execution-receipt");
    let result = result(&request, &execution_receipt_ref);
    let worker_receipt_ref = expected("worker_receipt.pass");
    let schedule = schedule(&flow, &request, ScheduleRefs {
        receipt_ref: worker_receipt_ref,
        result_ref: &result.result_ref,
    });
    pin(molten_preserves_core::view::FieldLabel("worker_schedule.receipt_ref"), &schedule.receipt_ref);
    let stage_order = ids(&["source", "map"]);
    let pass = WorkerScheduleReplayInput {
        schedule: &schedule,
        request: &request,
        result: Some(&result),
        expected_stage_order: &stage_order,
        expected_output_refs: &result.output_refs,
        expected_diagnostics: &[],
    };
    let report = validate_worker_schedule_replay(pass).expect("replay");
    pin(
        molten_preserves_core::view::FieldLabel(&format!("worker_replay.pass.{}", report.decision)),
        &report.replay_ref,
    );
    let reversed = ids(&["map", "source"]);
    let reordered = WorkerScheduleReplayInput {
        expected_stage_order: &reversed,
        ..pass
    };
    let report = validate_worker_schedule_replay(reordered).expect("reordered replay");
    pin(
        molten_preserves_core::view::FieldLabel(&format!("worker_replay.reordered.{}", report.decision)),
        &report.replay_ref,
    );
    let report = validate_worker_schedule_replay(WorkerScheduleReplayInput { result: None, ..pass }).expect("replay");
    pin(
        molten_preserves_core::view::FieldLabel(&format!("worker_replay.no_result.{}", report.decision)),
        &report.replay_ref,
    );
}
