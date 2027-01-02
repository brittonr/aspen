//! Job receipts and outcome records: builders parse back, refusals keep their text, and the
//! checkers record each failing check with its diagnostic.

use molten_preserves_core::build::*;

use crate::codec::*;
use crate::intake::*;
use crate::outcomes::*;

mod launches;
mod payloads;

fn content_ref(label: &str) -> String {
    canonical_hash(&string(label))
}

fn refs(labels: &[&str]) -> Vec<String> {
    labels.iter().map(|label| content_ref(label)).collect()
}

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn refusal<T: core::fmt::Debug>(result: crate::denial::Result<T>) -> String {
    result.expect_err("expected a refusal").to_string()
}

fn fields<'a>(value: &'a PackedValue, label: &str, arity: u64) -> &'a [PackedValue] {
    value.symbol_record_fields(label, arity).expect("record shape")
}

fn check_pairs(value: &PackedValue) -> Vec<(String, String)> {
    let items = record_sequence_values(value, "checks").expect("checks");
    let pair = |item: &PackedValue| {
        let check = simple_record_fields(item, "check", 2).expect("check");
        (
            required_string(&check[0], "name").expect("name"),
            required_string(&check[1], "status").expect("status"),
        )
    };
    items.iter().map(pair).collect()
}

fn admission_request() -> AdmissionRequest {
    let value = admission_request_value(AdmissionRequestValueInput {
        job_ref: &content_ref("job"),
        sync_ref: &content_ref("sync"),
        stage_ids: &ids(&["a", "b", "c"]),
        target_peer: "peer-b",
        policy_refs: &refs(&["policy"]),
        capability_refs: &refs(&["capability"]),
        evidence_refs: &refs(&["sync", "gate"]),
        resource_refs: &refs(&["resource"]),
    })
    .expect("admission request");
    parse_admission_request_value(&value).expect("parsed admission request")
}

fn admission_receipt(request: &AdmissionRequest, resource_verdict: &str, checks: &[(&str, &str)]) -> AdmissionReceipt {
    let value = admission_receipt_value(AdmissionReceiptValueInput {
        operation: "admit-loopback",
        decision: "pass",
        request,
        plan_ref: &content_ref("plan"),
        closure_refs: &refs(&["closure-b", "closure-a"]),
        stage_order: &ids(&["a", "b", "c"]),
        authority_receipt_refs: &refs(&["authority"]),
        source_gate_validation_refs: &refs(&["validation"]),
        resource_verdict,
        diagnostics: &[],
        checks,
    })
    .expect("admission receipt");
    parse_admission_receipt_value(&value).expect("parsed admission receipt")
}

struct ExecTarget<'a> {
    admission_ref: &'a str,
    target_peer: &'a str,
}

fn execution_request(target: ExecTarget<'_>) -> ExecutionRequest {
    let value = execution_request_value(ExecutionRequestValueInput {
        job_ref: &content_ref("job"),
        admission_ref: target.admission_ref,
        stage_ids: &ids(&["a", "b", "c"]),
        target_peer: target.target_peer,
        storage_profile_ref: &content_ref("storage"),
        cache_profile_ref: &content_ref("cache"),
        chunk_profile_ref: &content_ref("chunks"),
        policy_refs: &refs(&["policy"]),
        capability_refs: &refs(&["capability"]),
        resource_refs: &refs(&["resource"]),
    })
    .expect("execution request");
    parse_execution_request_value(&value).expect("parsed execution request")
}

fn submission() -> BlobRefSubmission {
    let content = |label: &str, size_bytes| ArtifactContentRef {
        content_ref: content_ref(label),
        size_bytes,
        format: "raw".to_string(),
        schema_ref: None,
    };
    let value = blob_ref_submission_value(BlobRefSubmissionValueInput {
        job_id: "job-1",
        operation_id: &content_ref("operation"),
        executable: content("executable", 10),
        inputs: vec![content("input", 5)],
        output_mode: "chunk-manifest",
        input_schema_refs: &[],
        output_schema_refs: &[],
        effect_manifest_refs: &refs(&["effect"]),
        handler_profile: "local-echo-v1",
        context_ref: &content_ref("context"),
        policy_refs: &refs(&["policy"]),
        provenance_refs: &refs(&["provenance"]),
        evidence_refs: &[],
    })
    .expect("submission");
    let parsed = parse_blob_ref_submission_value(&value).expect("parsed submission");
    assert_eq!(parsed.job_id, "job-1");
    assert_eq!(parsed.inputs.len(), 1);
    parsed
}

fn workflow_receipt_input<'a>(input_refs: &'a [String], checks: &'a [(&'a str, &'a str)]) -> WorkflowReceiptInput<'a> {
    WorkflowReceiptInput {
        operation: "stage",
        decision: "pass",
        job_ref: None,
        request_ref: None,
        stage_id: Some("a"),
        input_refs,
        output_refs: &[],
        cache_ref: None,
        effect_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
        diagnostics: &[],
        checks,
    }
}

// r[verify molten.job_dag.no_std_job_dag_kernel]
#[test]
fn workflow_receipt_parses_back_with_sorted_unique_refs() {
    let input_refs = refs(&["b", "a", "b"]);
    let job_ref = content_ref("job");
    let input = WorkflowReceiptInput {
        job_ref: Some(&job_ref),
        ..workflow_receipt_input(&input_refs, &[("ran", "pass")])
    };
    let value = workflow_receipt_value(input).expect("receipt");
    let receipt = parse_workflow_receipt(&value).expect("parsed");
    assert_eq!(receipt.receipt_ref, canonical_hash(&value));
    assert_eq!(receipt.job_ref.as_deref(), Some(job_ref.as_str()));
    assert_eq!(receipt.stage_id.as_deref(), Some("a"));
    assert_eq!(receipt.input_refs, sorted_unique(&input_refs));
    assert_eq!(receipt.checks, ids(&["ran", "canonical-receipt"]));
    assert_eq!(receipt.request_ref, None);
}

// r[verify molten.job_dag.no_std_job_dag_kernel]
#[test]
fn workflow_receipt_refuses_operation_decision_stage_and_ref() {
    let base = workflow_receipt_input(&[], &[]);
    let operation = refusal(workflow_receipt_value(WorkflowReceiptInput {
        operation: "launch",
        ..base
    }));
    assert_eq!(operation, "unsupported job receipt operation launch");
    let decision = refusal(workflow_receipt_value(WorkflowReceiptInput {
        decision: "maybe",
        ..base
    }));
    assert_eq!(decision, "unsupported job receipt decision maybe");
    let stage = refusal(workflow_receipt_value(WorkflowReceiptInput {
        stage_id: Some("bad id"),
        ..base
    }));
    assert_eq!(stage, "job node id bad id must use ascii alphanumeric, '-', '_' or '.'");
    let job_ref = refusal(workflow_receipt_value(WorkflowReceiptInput {
        job_ref: Some("not-a-ref"),
        ..base
    }));
    assert!(job_ref.starts_with("job receipt job ref must be a canonical blake3 content ref"), "{job_ref}");
    let bad_label = refusal(parse_workflow_receipt(&record("job-dag-receipt-v2", Vec::new())));
    assert_eq!(bad_label, "expected <job-dag-receipt-v1 ...>");
}

// r[verify molten.job_dag.no_std_job_dag_kernel]
#[test]
fn admission_receipt_parses_back_and_refuses_bad_resource_verdict() {
    let request = admission_request();
    let receipt = admission_receipt(&request, "pass", &[("no-execution", "pass")]);
    assert_eq!(receipt.job_ref, request.job_ref);
    assert_eq!(receipt.request_ref, request.request_ref);
    assert_eq!(receipt.sync_ref, request.sync_ref);
    assert_eq!(receipt.plan_ref, content_ref("plan"));
    assert_eq!(receipt.closure_refs, refs(&["closure-b", "closure-a"]));
    assert_eq!(receipt.stage_order, ids(&["a", "b", "c"]));
    assert!(receipt.source_gate_validation_refs.is_empty());
    assert!(receipt.refs.contains(&content_ref("validation")));
    assert!(receipt.refs.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(receipt.checks, ids(&["no-execution", "canonical-receipt"]));
    let plan_ref = content_ref("plan");
    let input = AdmissionReceiptValueInput {
        operation: "admit-plan",
        decision: "deny",
        request: &request,
        plan_ref: &plan_ref,
        closure_refs: &[],
        stage_order: &[],
        authority_receipt_refs: &[],
        source_gate_validation_refs: &[],
        resource_verdict: "unknown",
        diagnostics: &[],
        checks: &[],
    };
    let verdict = refusal(admission_receipt_value(input));
    assert_eq!(verdict, "unsupported job receipt decision unknown");
    let operation = refusal(admission_receipt_value(AdmissionReceiptValueInput { operation: "", ..input }));
    assert_eq!(operation, "job admission receipt operation cannot be empty");
}

// r[verify molten.job_dag.no_std_job_dag_kernel]
#[test]
fn admission_plan_records_stage_verdicts_in_order() {
    let request = admission_request();
    let verdicts = [
        AdmissionStageVerdict {
            stage_id: "a".into(),
            decision: "pass".into(),
            diagnostics: Vec::new(),
        },
        AdmissionStageVerdict {
            stage_id: "b".into(),
            decision: "deny".into(),
            diagnostics: ids(&["no artifact"]),
        },
    ];
    let value = admission_plan_value(AdmissionPlanRecordInput {
        request: &request,
        closure_refs: &refs(&["closure"]),
        stage_order: &ids(&["a", "b"]),
        stage_verdicts: &verdicts,
        authority_receipt_refs: &[],
        resource_verdict: "pass",
        decision: "deny",
        diagnostics: &ids(&["no artifact"]),
        checks: &[("trellis-topology", "pass")],
    });
    let plan = fields(&value, "job-admission-plan-v1", 14);
    assert_eq!(record_string(&plan[11], "decision").expect("decision"), "deny");
    assert_eq!(
        record_inner(&plan[8], "stage-verdicts").expect("verdicts"),
        sequence(stage_verdict_values(&verdicts))
    );
    let second = record("stage", vec![
        string("b"),
        string("deny"),
        record("diagnostics", vec![strings_value(&["no artifact"])]),
    ]);
    assert_eq!(stage_verdict_values(&verdicts)[1], second);
}
