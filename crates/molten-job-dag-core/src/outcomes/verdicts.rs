//! Target-side admission: the `job-admission-plan-v1` record and the `job-admission-receipt-v1`
//! that binds it to the admission request.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const ADMISSION_RECEIPT_ARITY: u64 = 15;

/// Every ref an admission receipt binds, unsorted: the request's job, sync, and request refs, the
/// plan, the closure, authority and source-gate validation receipts, then the request's policy,
/// capability, evidence, and resource refs.
fn admission_bound_refs<V>(input: &AdmissionReceiptValueInput<'_, V>) -> Vec<String> {
    let mut refs = vec![
        input.request.job_ref.clone(),
        input.request.sync_ref.clone(),
        input.request.request_ref.clone(),
        input.plan_ref.to_string(),
    ];
    refs.extend(input.closure_refs.iter().cloned());
    refs.extend(input.authority_receipt_refs.iter().cloned());
    refs.extend(input.source_gate_validation_refs.iter().cloned());
    refs.extend(input.request.policy_refs.iter().cloned());
    refs.extend(input.request.capability_refs.iter().cloned());
    refs.extend(input.request.evidence_refs.iter().cloned());
    refs.extend(input.request.resource_refs.iter().cloned());
    refs
}

/// The canonical admission receipt; refuses an empty operation, an unknown decision or resource
/// verdict, a malformed ref, or an invalid stage id.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn admission_receipt_value<V>(input: AdmissionReceiptValueInput<'_, V>) -> Result<PackedValue> {
    validate_non_empty(input.operation, molten_preserves_core::view::FieldLabel("job admission receipt operation"))?;
    validate_decision(input.decision)?;
    validate_ref(input.plan_ref, molten_preserves_core::view::FieldLabel("job admission receipt plan ref"))?;
    validate_refs(input.closure_refs, "job admission receipt closure ref")?;
    validate_refs(input.authority_receipt_refs, "job admission authority receipt ref")?;
    validate_refs(input.source_gate_validation_refs, "job admission source gate validation ref")?;
    validate_node_ids(input.stage_order)?;
    validate_decision(input.resource_verdict)?;
    let refs = admission_bound_refs(&input);
    let mut checks = input.checks.to_vec();
    checks.push(("canonical-receipt", "pass"));
    debug_assert!(refs.len() >= 4);
    debug_assert!(!checks.is_empty());
    Ok(record("job-admission-receipt-v1", vec![
        string(molten_preserves_core::schema::JOB_ADMISSION_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("job", vec![string(&input.request.job_ref)]),
        record("request", vec![string(&input.request.request_ref)]),
        record("artifact", vec![string(input.plan_ref)]),
        record("sync", vec![string(&input.request.sync_ref)]),
        record("target-peer", vec![string(&input.request.target_peer)]),
        record("closure", vec![refs_sequence(input.closure_refs)]),
        record("stages", vec![strings_value(input.stage_order)]),
        record("authority", vec![refs_sequence(input.authority_receipt_refs)]),
        record("resource-verdict", vec![string(input.resource_verdict)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        record("refs", vec![sorted_refs_value(&refs)]),
        checks_value(&checks),
    ]))
}

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn parse_admission_receipt_value(value: &PackedValue) -> Result<AdmissionReceipt> {
    let fields = top_record(value, "job-admission-receipt-v1", ADMISSION_RECEIPT_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_ADMISSION_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("job admission receipt"),
    )?;
    let checks = parse_checks(&fields[14])?;
    require_check(&checks, "canonical-receipt", molten_preserves_core::view::FieldLabel("job admission receipt"))?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(ADMISSION_RECEIPT_ARITY));
    debug_assert!(!checks.is_empty());
    Ok(AdmissionReceipt {
        receipt_ref: canonical_hash(value),
        operation: record_string(&fields[1], "operation")?,
        decision: record_string(&fields[2], "decision")?,
        job_ref: record_ref(&fields[3], "job")?,
        request_ref: record_ref(&fields[4], "request")?,
        plan_ref: record_ref(&fields[5], "artifact")?,
        sync_ref: record_ref(&fields[6], "sync")?,
        target_peer: record_string(&fields[7], "target-peer")?,
        closure_refs: record_ref_sequence(&fields[8], "closure")?,
        stage_order: record_node_id_sequence(&fields[9], "stages")?,
        authority_receipt_refs: record_ref_sequence(&fields[10], "authority")?,
        source_gate_validation_refs: Vec::new(),
        resource_verdict: record_string(&fields[11], "resource-verdict")?,
        diagnostics: record_string_sequence(&fields[12], "diagnostics")?,
        refs: record_ref_sequence(&fields[13], "refs")?,
        checks,
        value: value.clone(),
    })
}

/// The canonical admission plan: the request, its closure and Trellis stage order, each selected
/// stage's verdict, the authority receipts, and the resource and overall decisions.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn admission_plan_value<V>(input: AdmissionPlanRecordInput<'_, V>) -> PackedValue {
    record("job-admission-plan-v1", vec![
        string(molten_preserves_core::schema::JOB_ADMISSION_PLAN_SCHEMA),
        record("request", vec![string(&input.request.request_ref)]),
        record("job", vec![string(&input.request.job_ref)]),
        record("sync", vec![string(&input.request.sync_ref)]),
        record("target-peer", vec![string(&input.request.target_peer)]),
        record("stages", vec![strings_value(&input.request.stage_ids)]),
        record("closure", vec![refs_sequence(input.closure_refs)]),
        record("topology", vec![strings_value(input.stage_order)]),
        record("stage-verdicts", vec![sequence(stage_verdict_values(input.stage_verdicts))]),
        record("authority", vec![refs_sequence(input.authority_receipt_refs)]),
        record("resource-verdict", vec![string(input.resource_verdict)]),
        record("decision", vec![string(input.decision)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        checks_value(input.checks),
    ])
}

/// `<stage id decision <diagnostics [...]>>` for each verdict, in order.
pub fn stage_verdict_values(stage_verdicts: &[AdmissionStageVerdict]) -> Vec<PackedValue> {
    stage_verdicts
        .iter()
        .map(|verdict| {
            record("stage", vec![
                string(&verdict.stage_id),
                string(&verdict.decision),
                record("diagnostics", vec![strings_value(&verdict.diagnostics)]),
            ])
        })
        .collect()
}
