//! The generic `job-dag-receipt-v1` that install, run, stage, memo, and deny steps emit.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const JOB_RECEIPT_ARITY: u64 = 14;

/// The canonical receipt of one job step; refuses an unknown operation or decision, a malformed
/// ref, or an invalid stage id before building anything.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn workflow_receipt_value(input: WorkflowReceiptInput<'_>) -> Result<PackedValue> {
    validate_receipt_operation(input.operation)?;
    validate_decision(input.decision)?;
    validate_optional_ref(input.job_ref, "job receipt job ref")?;
    validate_optional_ref(input.request_ref, "job receipt request ref")?;
    if let Some(stage_id) = input.stage_id {
        validate_node_id(stage_id)?;
    }
    validate_refs(input.input_refs, "job receipt input ref")?;
    validate_refs(input.output_refs, "job receipt output ref")?;
    validate_optional_ref(input.cache_ref, "job receipt cache ref")?;
    validate_refs(input.effect_refs, "job receipt effect ref")?;
    validate_refs(input.policy_refs, "job receipt policy ref")?;
    validate_refs(input.evidence_refs, "job receipt evidence ref")?;
    let mut checks = input.checks.to_vec();
    checks.push(("canonical-receipt", "pass"));
    debug_assert!(!input.operation.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(record("job-dag-receipt-v1", vec![
        string(molten_preserves_core::schema::JOB_DAG_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("job", vec![optional_ref_value(input.job_ref)]),
        record("request", vec![optional_ref_value(input.request_ref)]),
        record("stage", vec![optional_text_value(input.stage_id)]),
        record("inputs", vec![sorted_refs_value(input.input_refs)]),
        record("outputs", vec![sorted_refs_value(input.output_refs)]),
        record("cache", vec![optional_ref_value(input.cache_ref)]),
        record("effects", vec![sorted_refs_value(input.effect_refs)]),
        record("policy", vec![sorted_refs_value(input.policy_refs)]),
        record("evidence", vec![sorted_refs_value(input.evidence_refs)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        checks_value(&checks),
    ]))
}

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn parse_workflow_receipt(value: &PackedValue) -> Result<WorkflowReceipt> {
    let fields = top_record(value, "job-dag-receipt-v1", JOB_RECEIPT_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_DAG_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("job dag receipt"),
    )?;
    let checks = parse_checks(&fields[13])?;
    require_check(&checks, "canonical-receipt", molten_preserves_core::view::FieldLabel("job dag receipt"))?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(JOB_RECEIPT_ARITY));
    debug_assert!(!checks.is_empty());
    Ok(WorkflowReceipt {
        receipt_ref: canonical_hash(value),
        operation: record_string(&fields[1], "operation")?,
        decision: record_string(&fields[2], "decision")?,
        job_ref: record_optional_ref(&fields[3], "job")?,
        request_ref: record_optional_ref(&fields[4], "request")?,
        stage_id: record_optional_string(&fields[5], "stage")?,
        input_refs: record_ref_sequence(&fields[6], "inputs")?,
        output_refs: record_ref_sequence(&fields[7], "outputs")?,
        cache_ref: record_optional_ref(&fields[8], "cache")?,
        checks,
        value: value.clone(),
    })
}
