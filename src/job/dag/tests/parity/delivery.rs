//! The remote-dataspace envelope that carries the capture's worker request: its envelope and
//! operation refs bind the request value and its authority and evidence refs.

use super::*;

pub(super) const ENVELOPE_ROWS: &[&str] = &["worker_delivery."];

/// The capture's passing loopback admission of the v1 graph's full stage order, built with the
/// kernel's receipt builder (the shell keeps no public one).
fn admission(job_ref: &str, stage_order: &[String]) -> JobAdmissionReceipt {
    let request = job_admission_request_value(AdmissionRequestValueInput {
        job_ref,
        sync_ref: &r("parity-sync-receipt"),
        stage_ids: &[],
        target_peer: "peer:parity",
        policy_refs: &[r("parity-admission-policy")],
        capability_refs: &[r("parity-admission-capability")],
        evidence_refs: &[r("parity-sync-receipt"), r("parity-source-gate")],
        resource_refs: &[r("parity-resource-a"), r("parity-resource-b")],
    })
    .expect("admission request value");
    let request = parse_job_admission_request_value(&request).expect("admission request");
    let input = molten_job_dag_core::outcomes::AdmissionReceiptValueInput {
        operation: "admit-loopback",
        decision: "pass",
        request: &request,
        plan_ref: &r("parity-admission-plan"),
        closure_refs: &[r("parity-closure-a"), r("parity-closure-b")],
        stage_order,
        authority_receipt_refs: &[r("parity-authority-receipt")],
        source_gate_validation_refs: &[r("parity-source-gate-validation")],
        resource_verdict: "pass",
        diagnostics: &[],
        checks: &[("loopback-admission", "pass"), ("no-execution", "pass")],
    };
    let receipt = molten_job_dag_core::outcomes::admission_receipt_value(input).expect("admission receipt value");
    let receipt = crate::workload::tree::bridge::convert::shell(receipt).expect("admission receipt shell value");
    let parsed = parse_job_admission_receipt_value(&receipt).expect("admission receipt");
    debug_assert_eq!(parsed.decision, "pass");
    debug_assert_eq!(parsed.stage_order, stage_order);
    parsed
}

/// The capture's execution request ref for `admission`.
fn execution_request_ref(job_ref: &str, admission: &JobAdmissionReceipt, stage_order: &[String]) -> String {
    let request = job_execution_request_value(ExecutionRequestValueInput {
        job_ref,
        admission_ref: &admission.receipt_ref,
        stage_ids: stage_order,
        target_peer: "peer:parity",
        storage_profile_ref: &r("parity-storage-profile"),
        cache_profile_ref: &r("parity-cache-profile"),
        chunk_profile_ref: &r("parity-chunk-profile"),
        policy_refs: &[r("parity-admission-policy")],
        capability_refs: &[r("parity-admission-capability")],
        resource_refs: &[r("parity-resource-a"), r("parity-resource-b")],
    })
    .expect("execution request value");
    parse_job_execution_request_value(&request).expect("execution request").request_ref
}

/// The capture's worker request value for the v1 graph's `source` and `map` stages.
fn worker_request_value() -> IoValue {
    let job_ref = v1_dag().job_ref;
    let stage_order = ids(&["source", "map", "filter", "out"]);
    let admission = admission(&job_ref, &stage_order);
    job_worker_request_value(WorkerRequestValueInput {
        job_ref: &job_ref,
        target_peer: "peer:parity",
        stage_ids: &ids(&["source", "map"]),
        sync_ref: &r("parity-sync-receipt"),
        admission_ref: &admission.receipt_ref,
        execution_request_ref: &execution_request_ref(&job_ref, &admission, &stage_order),
        authority_refs: &[r("parity-worker-authority")],
        resource_refs: &[r("parity-resource-a")],
        peer_bootstrap_refs: &[r("parity-peer-bootstrap")],
        node_identity_refs: &[r("parity-node-identity")],
        evidence_refs: &[r("parity-sync-receipt"), admission.receipt_ref.clone()],
    })
    .expect("worker request value")
}

#[test]
fn worker_envelope_matches_base_capture() {
    let payload = worker_request_value();
    let request = parse_job_worker_request_value(&payload).expect("worker request");
    let envelope =
        crate::meshspace::meshbody::wire::craft::incoming_envelope_fixture(crate::meshspace::EnvelopeInput {
            from_peer: "peer:parity-source".to_owned(),
            from_actor: "parity-worker".to_owned(),
            to_peer: "peer:parity".to_owned(),
            topic: "molten.job.worker".to_owned(),
            operation: crate::meshspace::Operation::Message,
            payload,
            content_refs: Vec::new(),
            capability_refs: request.authority_refs,
            evidence_refs: request.evidence_refs,
        })
        .expect("worker envelope");
    let rows = [
        row("worker_delivery.envelope_ref", envelope.envelope_ref),
        row("worker_delivery.operation_ref", envelope.operation_ref),
    ];
    pin_group(ENVELOPE_ROWS, rows);
}
