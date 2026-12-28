//! Receiver-side remote execution admission: the request passes only when every missing
//! dependency was fetched as selected and hash-verified, and the request's capabilities, policy,
//! provenance, source-gate and resource evidence are all admitted locally. Transport delivery is
//! never authority.

use molten_preserves_core::bounded::VecSink;
use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const RECEIPT_ARITY: u64 = REMOTE_EXECUTION_ADMISSION_RECEIPT_FIELDS + 1;
const DIAGNOSTICS_LABEL: &str = "remote execution admission diagnostics";

struct RemoteExecutionAdmissionValueInput<'a> {
    decision: &'a str,
    request_ref: &'a str,
    execution_id: &'a str,
    root_artifact_ref: &'a str,
    closure_plan_ref: &'a str,
    fetched_refs: &'a [String],
    verified_artifact_refs: &'a [String],
    handler_profile_admission_ref: &'a str,
    diagnostics: &'a [String],
    evidence_refs: &'a [String],
}

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn admit_remote_execution(input: RemoteExecutionAdmissionInput) -> Result<RemoteExecutionAdmissionReceipt> {
    let request = parse_remote_execution_request(&input.request)?;
    let plan = parse_remote_execution_closure_plan(&input.closure_plan)?;
    validate_refs(&input.fetched_refs, "remote execution fetched ref")?;
    validate_refs(&input.verified_artifact_refs, "remote execution verified artifact ref")?;
    validate_refs(&input.admitted_capability_refs, "remote execution admitted capability ref")?;
    validate_ref(&input.handler_profile_admission_ref, "remote execution handler profile admission ref")?;
    validate_refs(&input.local_policy_refs, "remote execution local policy ref")?;
    validate_refs(&input.provenance_receipt_refs, "remote execution provenance receipt ref")?;
    validate_refs(&input.source_gate_receipt_refs, "remote execution source gate receipt ref")?;
    validate_refs(&input.resource_receipt_refs, "remote execution resource receipt ref")?;
    validate_refs(&input.evidence_refs, "remote execution admission evidence ref")?;
    let diagnostics = remote_execution_admission_diagnostics(&request, &plan, &input)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = remote_execution_admission_receipt_value(&RemoteExecutionAdmissionValueInput {
        decision,
        request_ref: &request.request_ref,
        execution_id: &request.execution_id,
        root_artifact_ref: &request.root_artifact_ref,
        closure_plan_ref: &plan.plan_ref,
        fetched_refs: &input.fetched_refs,
        verified_artifact_refs: &input.verified_artifact_refs,
        handler_profile_admission_ref: &input.handler_profile_admission_ref,
        diagnostics: &diagnostics,
        evidence_refs: &input.evidence_refs,
    })?;
    Ok(RemoteExecutionAdmissionReceipt {
        receipt_ref: canonical_hash(&value),
        decision: decision.to_string(),
        request_ref: request.request_ref,
        execution_id: request.execution_id,
        root_artifact_ref: request.root_artifact_ref,
        closure_plan_ref: plan.plan_ref,
        fetched_refs: input.fetched_refs,
        verified_artifact_refs: input.verified_artifact_refs,
        handler_profile_admission_ref: input.handler_profile_admission_ref,
        diagnostics,
        evidence_refs: input.evidence_refs,
        value,
    })
}

pub fn parse_remote_execution_admission_receipt(value: &PackedValue) -> Result<RemoteExecutionAdmissionReceipt> {
    let fields = simple_record_fields(value, "remote-execution-admission-receipt-v1", RECEIPT_ARITY)?;
    require_schema(&fields[0], REMOTE_EXECUTION_ADMISSION_RECEIPT_SCHEMA, "remote execution admission receipt schema")?;
    let checks = parse_checks(&fields[12])?;
    require_check(&checks, "receiver-closure-complete", "remote execution admission receipt")?;
    Ok(RemoteExecutionAdmissionReceipt {
        receipt_ref: canonical_hash(value),
        decision: record_string(&fields[1], "decision")?,
        request_ref: record_ref(&fields[2], "request")?,
        execution_id: record_string(&fields[3], "execution")?,
        root_artifact_ref: record_ref(&fields[4], "root")?,
        closure_plan_ref: record_ref(&fields[5], "closure-plan")?,
        fetched_refs: record_ref_sequence(&fields[6], "fetched")?,
        verified_artifact_refs: record_ref_sequence(&fields[7], "verified")?,
        handler_profile_admission_ref: record_ref(&fields[8], "handler-profile-admission")?,
        diagnostics: record_string_sequence(&fields[9], "diagnostics")?,
        evidence_refs: record_ref_sequence(&fields[10], "evidence")?,
        value: value.clone(),
    })
}

fn remote_execution_admission_receipt_value(input: &RemoteExecutionAdmissionValueInput<'_>) -> Result<PackedValue> {
    validate_worker_decision(input.decision)?;
    validate_ref(input.request_ref, "remote execution admission request ref")?;
    validate_non_empty(input.execution_id, "remote execution admission id")?;
    validate_ref(input.root_artifact_ref, "remote execution admission root ref")?;
    validate_ref(input.closure_plan_ref, "remote execution admission closure plan ref")?;
    validate_refs(input.fetched_refs, "remote execution admission fetched ref")?;
    validate_refs(input.verified_artifact_refs, "remote execution admission verified ref")?;
    validate_ref(input.handler_profile_admission_ref, "remote execution admission handler profile admission ref")?;
    validate_refs(input.evidence_refs, "remote execution admission evidence ref")?;
    let refs = remote_execution_admission_refs(input)?;
    Ok(record("remote-execution-admission-receipt-v1", vec![
        string(REMOTE_EXECUTION_ADMISSION_RECEIPT_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("request", vec![string(input.request_ref)]),
        record("execution", vec![string(input.execution_id)]),
        record("root", vec![string(input.root_artifact_ref)]),
        record("closure-plan", vec![string(input.closure_plan_ref)]),
        record("fetched", vec![sorted_refs_value(input.fetched_refs)]),
        record("verified", vec![sorted_refs_value(input.verified_artifact_refs)]),
        record("handler-profile-admission", vec![string(input.handler_profile_admission_ref)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        record("evidence", vec![sorted_refs_value(input.evidence_refs)]),
        record("refs", vec![refs_sequence(&refs)]),
        passing_checks(&[
            "receiver-closure-complete",
            "fetch-hash-verified",
            "handler-profile-admission-bound",
            "capability-policy-provenance-resource-bound",
            "transport-is-not-authority",
        ]),
    ]))
}

/// Every ref the receipt binds, distinct and in ascending order.
fn remote_execution_admission_refs(input: &RemoteExecutionAdmissionValueInput<'_>) -> Result<Vec<String>> {
    let mut refs = vec![
        input.request_ref.to_string(),
        input.root_artifact_ref.to_string(),
        input.closure_plan_ref.to_string(),
        input.handler_profile_admission_ref.to_string(),
    ];
    extend_cloned_bounded(&mut refs, input.fetched_refs, MAX_JOB_REFS, "remote execution admission refs")?;
    extend_cloned_bounded(&mut refs, input.verified_artifact_refs, MAX_JOB_REFS, "remote execution admission refs")?;
    extend_cloned_bounded(&mut refs, input.evidence_refs, MAX_JOB_REFS, "remote execution admission refs")?;
    Ok(sorted_unique(&refs))
}

fn remote_execution_admission_diagnostics(
    request: &RemoteExecutionRequest,
    plan: &RemoteExecutionClosurePlan,
    input: &RemoteExecutionAdmissionInput,
) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    if plan.root_artifact_ref != request.root_artifact_ref {
        push_remote_execution_static_diagnostic(&mut diagnostics, "closure plan root does not match request")?;
    }
    extend_cloned_bounded(&mut diagnostics, &plan.diagnostics, MAX_REMOTE_EXECUTION_DIAGNOSTICS, DIAGNOSTICS_LABEL)?;
    push_remote_execution_fetch_diagnostics(&mut diagnostics, plan, input)?;
    push_remote_execution_binding_diagnostics(&mut diagnostics, request, input)?;
    push_remote_execution_evidence_diagnostics(&mut diagnostics, input)?;
    Ok(diagnostics)
}

fn push_remote_execution_fetch_diagnostics(
    diagnostics: &mut impl VecSink<String>,
    plan: &RemoteExecutionClosurePlan,
    input: &RemoteExecutionAdmissionInput,
) -> Result<()> {
    for missing_ref in &plan.missing_refs {
        if !input.fetched_refs.contains(missing_ref) {
            push_remote_execution_diagnostic(diagnostics, "missing dependency was not fetched", missing_ref)?;
        }
    }
    for fetched_ref in &input.fetched_refs {
        if !plan.selected_fetch_refs.contains(fetched_ref) {
            push_remote_execution_diagnostic(diagnostics, "fetched ref was not receiver-selected", fetched_ref)?;
        }
        if !input.verified_artifact_refs.contains(fetched_ref) {
            push_remote_execution_diagnostic(diagnostics, "fetched ref lacks hash verification", fetched_ref)?;
        }
    }
    Ok(())
}

fn push_remote_execution_binding_diagnostics(
    diagnostics: &mut impl VecSink<String>,
    request: &RemoteExecutionRequest,
    input: &RemoteExecutionAdmissionInput,
) -> Result<()> {
    for capability_ref in &request.capability_refs {
        if !input.admitted_capability_refs.contains(capability_ref) {
            push_remote_execution_diagnostic(diagnostics, "missing admitted capability", capability_ref)?;
        }
    }
    for policy_ref in &request.policy_refs {
        if !input.local_policy_refs.contains(policy_ref) {
            push_remote_execution_diagnostic(diagnostics, "local policy did not admit policy ref", policy_ref)?;
        }
    }
    Ok(())
}

fn push_remote_execution_evidence_diagnostics(
    diagnostics: &mut impl VecSink<String>,
    input: &RemoteExecutionAdmissionInput,
) -> Result<()> {
    if input.handler_profile_admission_ref.is_empty() {
        push_remote_execution_static_diagnostic(diagnostics, "missing handler profile admission ref")?;
    }
    if input.provenance_receipt_refs.is_empty() {
        push_remote_execution_static_diagnostic(diagnostics, "missing provenance admission evidence")?;
    }
    if input.source_gate_receipt_refs.is_empty() {
        push_remote_execution_static_diagnostic(diagnostics, "missing source-gate evidence")?;
    }
    if input.resource_receipt_refs.is_empty() {
        push_remote_execution_static_diagnostic(diagnostics, "missing resource admission evidence")?;
    }
    Ok(())
}

fn push_remote_execution_diagnostic(
    diagnostics: &mut impl VecSink<String>,
    reason: &str,
    reference: &str,
) -> Result<()> {
    push_bounded(
        diagnostics,
        format!("remote execution {reason}: {reference}"),
        MAX_REMOTE_EXECUTION_DIAGNOSTICS,
        DIAGNOSTICS_LABEL,
    )
}

fn push_remote_execution_static_diagnostic(diagnostics: &mut impl VecSink<String>, reason: &str) -> Result<()> {
    push_bounded(
        diagnostics,
        format!("remote execution {reason}"),
        MAX_REMOTE_EXECUTION_DIAGNOSTICS,
        DIAGNOSTICS_LABEL,
    )
}
