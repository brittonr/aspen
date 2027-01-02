//! Job DAG, analysis, admission, execution, blob-ref and sync loopback receipts with fixed inputs.

use super::*;

fn receipt(input: WorkflowReceiptInput<'_>) -> String {
    canonical_hash(&workflow_receipt_value(input).expect("job receipt"))
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn workflow_receipts_match_base() {
    let flow = flow();
    let policy = [r("parity-receipt-policy")];
    let outputs = [r("parity-receipt-output")];
    let inputs = [r("parity-receipt-input")];
    let evidence = [r("parity-receipt-evidence")];
    let cache_ref = r("parity-receipt-cache");
    let request_ref = r("parity-receipt-request");
    let run = WorkflowReceiptInput {
        operation: "run",
        decision: "pass",
        job_ref: Some(&flow.dag.job_ref),
        request_ref: Some(&request_ref),
        stage_id: None,
        input_refs: &[],
        output_refs: &outputs,
        cache_ref: None,
        effect_refs: &[],
        policy_refs: &policy,
        evidence_refs: &evidence,
        diagnostics: &[],
        checks: &[("stage-receipts-bound", "pass")],
    };
    pin(molten_preserves_core::view::FieldLabel("job_receipt.run"), &receipt(run));
    let stage = WorkflowReceiptInput {
        operation: "stage",
        stage_id: Some("map"),
        input_refs: &inputs,
        cache_ref: Some(&cache_ref),
        effect_refs: &[r("parity-receipt-effect")],
        checks: &[
            ("eval-cache-miss", "pass"),
            ("stage-executed", "pass"),
            ("memo-key-bound", "pass"),
        ],
        ..run
    };
    pin(molten_preserves_core::view::FieldLabel("job_receipt.stage"), &receipt(stage));
    let memo = WorkflowReceiptInput {
        operation: "memo-hit",
        effect_refs: &[],
        evidence_refs: core::slice::from_ref(&cache_ref),
        checks: &[
            ("eval-cache-hit", "pass"),
            ("memo-key-bound", "pass"),
            ("policy-current-revalidation", "pass"),
        ],
        ..stage
    };
    pin(molten_preserves_core::view::FieldLabel("job_receipt.memo_hit"), &receipt(memo));
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn deny_and_analysis_receipts_match_base() {
    let flow = flow();
    let request_ref = r("parity-receipt-request");
    let denied = ids(&["parity denied"]);
    let deny = WorkflowReceiptInput {
        operation: "deny",
        decision: "deny",
        job_ref: None,
        request_ref: None,
        stage_id: None,
        input_refs: &[],
        output_refs: &[],
        cache_ref: None,
        effect_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
        diagnostics: &denied,
        checks: &[("parity-check", "fail")],
    };
    pin(molten_preserves_core::view::FieldLabel("job_receipt.deny"), &receipt(deny));
    let analysis = analysis_receipt_value(AnalysisReceiptValueInput {
        label: "job-plan-receipt-v1",
        schema: molten_preserves_core::schema::JOB_PLAN_RECEIPT_SCHEMA,
        operation: "plan",
        job_ref: &flow.dag.job_ref,
        request_ref: &request_ref,
        artifact_ref: &r("parity-plan-artifact"),
        diagnostics: &ids(&["parity note"]),
        checks: &[("trellis-topo-order", "pass")],
    })
    .expect("analysis receipt");
    pin(molten_preserves_core::view::FieldLabel("analysis_receipt.plan"), &canonical_hash(&analysis));
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn admission_and_execution_receipts_match_base() {
    let flow = flow();
    pin(
        molten_preserves_core::view::FieldLabel("admission_receipt.receipt_ref"),
        &flow.admission.receipt_ref,
    );
    let stage_refs = [
        r("parity-stage-a"),
        r("parity-stage-b"),
        r("parity-stage-c"),
        r("parity-stage-d"),
    ];
    let pass = execution_receipt_value(ExecutionReceiptValueInput {
        decision: "pass",
        request: &flow.execution,
        admission: &flow.admission,
        stage_receipt_refs: &stage_refs,
        output_refs: &[r("parity-execution-output")],
        run_receipt_refs: &[r("parity-execution-run")],
        diagnostics: &[],
        checks: &[("admission-ref-binding", "pass"), ("admission-pass", "pass")],
    })
    .expect("execution receipt");
    pin(molten_preserves_core::view::FieldLabel("execution_receipt.pass"), &canonical_hash(&pass));
    let deny = execution_receipt_value(ExecutionReceiptValueInput {
        decision: "deny",
        request: &flow.execution,
        admission: &flow.admission,
        stage_receipt_refs: &[],
        output_refs: &[],
        run_receipt_refs: &[],
        diagnostics: &ids(&["parity execution denied"]),
        checks: &[("admission-ref-binding", "fail")],
    })
    .expect("execution deny receipt");
    pin(molten_preserves_core::view::FieldLabel("execution_receipt.deny"), &canonical_hash(&deny));
    let missing = missing_admission_execution_receipt_value(&flow.execution, "parity missing admission");
    pin(
        molten_preserves_core::view::FieldLabel("execution_receipt.missing_admission"),
        &canonical_hash(&missing),
    );
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn admission_plan_records_match_base() {
    let flow = flow();
    let verdicts = vec![
        AdmissionStageVerdict {
            stage_id: "source".to_string(),
            decision: "pass".to_string(),
            diagnostics: Vec::new(),
        },
        AdmissionStageVerdict {
            stage_id: "map".to_string(),
            decision: "deny".to_string(),
            diagnostics: ids(&["parity stage denied"]),
        },
    ];
    pin(
        molten_preserves_core::view::FieldLabel("admission.verdict_values"),
        &canonical_hash(&sequence(stage_verdict_values(&verdicts))),
    );
    let plan = admission_plan_value(AdmissionPlanRecordInput {
        request: &flow.admission_request,
        closure_refs: &[r("parity-closure-a"), r("parity-closure-b")],
        stage_order: &flow.stage_order,
        stage_verdicts: &verdicts,
        authority_receipt_refs: &[r("parity-authority-receipt")],
        resource_verdict: "pass",
        decision: "deny",
        diagnostics: &ids(&["parity stage denied"]),
        checks: &[("target-closure-present", "pass"), ("executable-artifact-gate", "fail")],
    });
    pin(molten_preserves_core::view::FieldLabel("admission.plan_record"), &canonical_hash(&plan));
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn blob_ref_statuses_and_receipts_match_base() {
    let (_, submission) = submission();
    let queued = blob_ref_status_value(&submission, "queued", &[], &[("submission-valid", "pass")]).expect("queued");
    pin(molten_preserves_core::view::FieldLabel("blob_status.queued"), &canonical_hash(&queued));
    let manifest = r("parity-output-manifest");
    let complete =
        blob_ref_status_value(&submission, "complete", core::slice::from_ref(&manifest), &[("output-ready", "pass")])
            .expect("complete");
    pin(molten_preserves_core::view::FieldLabel("blob_status.complete"), &canonical_hash(&complete));
    let pass = blob_ref_receipt_value(BlobRefReceiptValueInput {
        decision: "pass",
        submission: &submission,
        status_refs: &[canonical_hash(&queued), canonical_hash(&complete)],
        verify_refs: &[r("parity-verify")],
        fetch_refs: &[r("parity-fetch")],
        pin_refs: &[r("parity-pin")],
        cleanup_refs: &[r("parity-cleanup")],
        output_manifest_ref: Some(&manifest),
        output_put_ref: Some(&r("parity-output-put")),
        diagnostics: &[],
        checks: &[("content-verified", "pass")],
    })
    .expect("blob pass receipt");
    pin(molten_preserves_core::view::FieldLabel("blob_receipt.pass"), &canonical_hash(&pass));
    let deny = blob_ref_receipt_value(BlobRefReceiptValueInput {
        decision: "deny",
        submission: &submission,
        status_refs: &[canonical_hash(&queued)],
        verify_refs: &[],
        fetch_refs: &[],
        pin_refs: &[],
        cleanup_refs: &[],
        output_manifest_ref: None,
        output_put_ref: None,
        diagnostics: &ids(&["parity blob denied"]),
        checks: &[("content-verified", "fail")],
    })
    .expect("blob deny receipt");
    pin(molten_preserves_core::view::FieldLabel("blob_receipt.deny"), &canonical_hash(&deny));
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn sync_loopback_receipts_match_base() {
    let flow = flow();
    let request = parse_sync_request_value(&flow.sync_value).expect("sync request");
    let plan_ref = r("parity-sync-plan");
    let closure = [r("parity-closure-a"), r("parity-closure-b")];
    let provenance = [r("parity-provenance-receipt")];
    let present = [r("parity-closure-a")];
    let pass = SyncReceiptValueInput {
        request: &request,
        plan_ref: &plan_ref,
        closure_refs: &closure,
        decision: "pass",
        installed_refs: &[r("parity-closure-b")],
        already_present_refs: &present,
        provenance_receipt_refs: &provenance,
        diagnostics: &[],
    };
    pin(
        molten_preserves_core::view::FieldLabel("sync_loopback_receipt.pass"),
        &canonical_hash(&sync_receipt_value(pass).expect("sync pass")),
    );
    let denied = ids(&["parity provenance denied"]);
    let deny = SyncReceiptValueInput {
        decision: "deny",
        installed_refs: &[],
        diagnostics: &denied,
        ..pass
    };
    pin(
        molten_preserves_core::view::FieldLabel("sync_loopback_receipt.deny"),
        &canonical_hash(&sync_receipt_value(deny).expect("sync deny")),
    );
}
