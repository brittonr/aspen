//! Loopback execution receipts and the admission binding and readiness checkers.

use super::*;

// r[verify molten.job_dag.no_std_job_dag_kernel]
#[test]
fn execution_receipt_pairs_stages_past_the_last_stage_receipt_with_none() {
    let request = admission_request();
    let admission = admission_receipt(&request, "pass", &[]);
    let execution = execution_request(&admission.receipt_ref, "peer-b");
    let stage_receipts = refs(&["stage-a"]);
    let input = ExecutionReceiptValueInput {
        decision: "pass",
        request: &execution,
        admission: &admission,
        stage_receipt_refs: &stage_receipts,
        output_refs: &refs(&["output"]),
        run_receipt_refs: &refs(&["run"]),
        diagnostics: &[],
        checks: &[],
    };
    let value = job_execution_receipt_value(input).expect("execution receipt");
    let receipt = fields(&value, "job-execution-receipt-v1", 16);
    let stages = record_sequence_values(&receipt[10], "stages").expect("stages");
    assert_eq!(stages[0], record("stage", vec![string("a"), optional_ref_value(Some(&stage_receipts[0]))]));
    assert_eq!(stages[1], record("stage", vec![string("b"), optional_ref_value(None)]));
    assert_eq!(stages.len(), 3);
    let bound = record_ref_sequence(&receipt[14], "refs").expect("refs");
    assert!(bound.contains(&admission.plan_ref));
    assert!(bound.contains(&content_ref("run")));
    let decision = refusal(job_execution_receipt_value(ExecutionReceiptValueInput {
        decision: "maybe",
        ..input
    }));
    assert_eq!(decision, "unsupported job receipt decision maybe");
}

// r[verify molten.job_dag.no_std_job_dag_kernel]
#[test]
fn missing_admission_receipt_denies_without_stages() {
    let execution = execution_request(&content_ref("absent admission"), "peer-b");
    let value = missing_admission_execution_receipt_value(&execution, "admission unreadable");
    let receipt = fields(&value, "job-execution-receipt-v1", 16);
    assert_eq!(record_string(&receipt[2], "decision").expect("decision"), "deny");
    let sync_ref = local_ref("missing-execution-sync", &execution.admission_ref);
    assert_eq!(record_ref(&receipt[6], "sync").expect("sync"), sync_ref);
    assert_eq!(record_string_sequence(&receipt[13], "diagnostics").expect("notes"), ids(&["admission unreadable"]));
    assert!(record_ref_sequence(&receipt[14], "refs").expect("refs").contains(&execution.request_ref));
    let checks = check_pairs(&receipt[15]);
    assert_eq!(checks[0], ("admission-required".to_string(), "fail".to_string()));
}

// r[verify molten.job_dag.no_std_job_dag_kernel]
#[test]
fn receipt_bindings_report_each_mismatch() {
    let request = admission_request();
    let admission = admission_receipt(&request, "pass", &[]);
    let (mut diagnostics, mut checks) = (Vec::new(), Vec::new());
    check_receipt_bindings(
        &execution_request(&admission.receipt_ref, "peer-b"),
        &admission,
        &mut diagnostics,
        &mut checks,
    );
    assert!(diagnostics.is_empty());
    assert!(checks.iter().all(|(_, status)| *status == "pass"));
    assert_eq!(checks.len(), 4);
    let denied = JobAdmissionReceipt {
        decision: "deny".into(),
        job_ref: content_ref("other"),
        ..admission
    };
    let other = execution_request(&content_ref("elsewhere"), "peer-c");
    let (mut diagnostics, mut checks) = (Vec::new(), Vec::new());
    check_receipt_bindings(&other, &denied, &mut diagnostics, &mut checks);
    let names = [
        "admission-ref-binding",
        "admission-pass",
        "job-ref-binding",
        "target-peer-binding",
    ];
    assert_eq!(checks, names.map(|name| (name, "fail")).to_vec());
    assert_eq!(diagnostics[1], "job execution admission decision is deny");
    assert_eq!(diagnostics[3], "job execution target peer peer-c does not match admission target peer peer-b");
    assert_eq!(diagnostics.len(), 4);
}

// r[verify molten.job_dag.no_std_job_dag_kernel]
#[test]
fn admission_readiness_reports_each_missing_condition() {
    let request = admission_request();
    let names = [
        "target-closure-present",
        "trellis-topology",
        "executable-artifact-gate",
        "capability-authority-context",
        "resource-profile",
        "sync-evidence-bound",
        "strict-octet-source-gate-bound",
        "no-execution",
    ];
    let ready = admission_receipt(&request, "pass", &names.map(|name| (name, "pass")));
    let (mut diagnostics, mut checks) = (Vec::new(), Vec::new());
    check_admission_readiness(&ready, &mut diagnostics, &mut checks);
    assert!(diagnostics.is_empty());
    assert!(checks.iter().all(|(_, status)| *status == "pass"));
    let unready = JobAdmissionReceipt {
        authority_receipt_refs: Vec::new(),
        ..admission_receipt(&request, "deny", &[])
    };
    let (mut diagnostics, mut checks) = (Vec::new(), Vec::new());
    check_admission_readiness(&unready, &mut diagnostics, &mut checks);
    let failed = [
        "admission-checkset",
        "authority-receipt-binding",
        "resource-profile-binding",
    ];
    assert_eq!(checks, failed.map(|name| (name, "fail")).to_vec());
    assert_eq!(
        diagnostics,
        ids(&[
            "job execution admission receipt is missing required target-side checks",
            "job execution admission has no authority receipt refs",
            "job execution resource verdict is deny",
        ])
    );
}
