//! Worker delivery: a target peer runs a job worker request delivered over the remote dataspace
//! through loopback execution on its own state, and records the assignment, statuses, result and
//! receipt of that run, importing them into its ledger when one is given.

type DeliveryChecks = super::super::agent::inspection::DeliveryChecks;
type WorkerOutputs = super::super::agent::inspection::WorkerOutputs;
type DeliveryBinding<'a> = molten_job_dag_core::delegation::DeliveryBinding<'a>;
type WorkerStatusInput<'a> = molten_job_dag_core::delegation::WorkerStatusValueInput<'a, super::super::IoValue>;

const STATUSES_LABEL: &str = "job worker statuses";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobWorkerExecution {
    pub request: Option<super::super::JobWorkerRequest>,
    pub assignment_value: super::super::IoValue,
    pub status_values: Vec<super::super::IoValue>,
    pub result: super::super::JobWorkerResult,
    pub receipt_ref: String,
    pub receipt_value: super::super::IoValue,
    pub execution: Option<super::super::JobExecutionLoopback>,
}

#[derive(Debug, Clone, Copy)]
pub struct JobWorkerExecuteInput<'a> {
    pub target_registry: &'a super::super::FilePath,
    pub storage_root: &'a super::super::FilePath,
    pub cache_root: &'a super::super::FilePath,
    pub chunk_root: &'a super::super::FilePath,
    pub delivery: &'a crate::meshspace::Delivery,
    pub delivery_log: Option<&'a crate::meshspace::DeliveryLog>,
    pub admission_receipt_value: &'a super::super::IoValue,
    pub execution_request_value: &'a super::super::IoValue,
    pub ledger_root: Option<&'a super::super::FilePath>,
}

struct WorkerRun {
    status_values: Vec<super::super::IoValue>,
    execution: Option<super::super::JobExecutionLoopback>,
}

struct FinishDeliveryInput<'a> {
    input: JobWorkerExecuteInput<'a>,
    request: super::super::JobWorkerRequest,
    assignment_value: super::super::IoValue,
    assignment_ref: String,
    delivery: DeliveryChecks,
    run: WorkerRun,
}

/// The settled outcome a worker result and receipt record.
struct Verdict<'a> {
    decision: &'static str,
    outputs: &'a WorkerOutputs,
    diagnostics: &'a [String],
    checks: &'a [(&'static str, &'static str)],
}

pub fn execute_worker_delivery(input: JobWorkerExecuteInput<'_>) -> super::super::Result<JobWorkerExecution> {
    let request = super::super::parse_job_worker_request_value(&input.delivery.envelope.payload)?;
    let assignment_value = super::super::bridge::convert::shell(
        molten_job_dag_core::delegation::worker_assignment_value(&request, binding(input.delivery)),
    )?;
    let assignment_ref = crate::codec::canonical_hash(&assignment_value)?;
    let delivery = super::super::agent::inspection::collect_delivery_checks(&input, &request)?;
    let run = run_delivery(&input, &request, &delivery)?;
    finish_delivery(FinishDeliveryInput {
        input,
        request,
        assignment_value,
        assignment_ref,
        delivery,
        run,
    })
}

pub fn live_unrecorded_worker_result(input: JobWorkerExecuteInput<'_>) -> super::super::Result<JobWorkerExecution> {
    let without_log = JobWorkerExecuteInput {
        delivery_log: None,
        ..input
    };
    execute_worker_delivery(without_log)
}

fn binding(delivery: &crate::meshspace::Delivery) -> DeliveryBinding<'_> {
    DeliveryBinding {
        from_peer: &delivery.envelope.from_peer,
        envelope_ref: &delivery.envelope.envelope_ref,
        operation_ref: &delivery.envelope.operation_ref,
    }
}

fn status_value(input: WorkerStatusInput<'_>) -> super::super::Result<super::super::IoValue> {
    let value =
        molten_job_dag_core::delegation::worker_status_value(input).map_err(super::super::bridge::convert::denied)?;
    super::super::bridge::convert::shell(value)
}

fn run_delivery(
    input: &JobWorkerExecuteInput<'_>,
    request: &super::super::JobWorkerRequest,
    delivery: &DeliveryChecks,
) -> super::super::Result<WorkerRun> {
    let mut status_values = vec![status_value(WorkerStatusInput {
        request,
        delivery: binding(input.delivery),
        state: "received",
        execution_receipt_ref: None,
        diagnostics: &delivery.diagnostics,
        checks: &[("request-envelope-bound", super::super::bridge::fields::status(delivery.is_preliminary_pass))],
    })?];
    if !delivery.is_preliminary_pass {
        return Ok(WorkerRun {
            status_values,
            execution: None,
        });
    }
    let running_status = status_value(WorkerStatusInput {
        request,
        delivery: binding(input.delivery),
        state: "running",
        execution_receipt_ref: None,
        diagnostics: &[],
        checks: &[("target-side-admission-verified", "pass")],
    })?;
    super::super::bridge::fields::push_bounded(
        &mut status_values,
        running_status,
        super::super::bridge::fields::MAX_JOB_REFS,
        STATUSES_LABEL,
    )?;
    let execution = super::super::execution_loopback(super::super::ExecutionLoopbackInput {
        target_registry: input.target_registry,
        storage_root: input.storage_root,
        cache_root: input.cache_root,
        chunk_root: input.chunk_root,
        admission_receipt_value: input.admission_receipt_value,
        request_value: input.execution_request_value,
    })?;
    debug_assert!(delivery.is_preliminary_pass);
    debug_assert_eq!(status_values.len(), 2);
    Ok(WorkerRun {
        status_values,
        execution: Some(execution),
    })
}

fn finish_delivery(mut input: FinishDeliveryInput<'_>) -> super::super::Result<JobWorkerExecution> {
    let mut diagnostics = input.delivery.diagnostics.clone();
    let outputs = super::super::agent::inspection::worker_outputs(
        &input.request,
        input.run.execution.as_ref(),
        &mut diagnostics,
    )?;
    let decision = input.delivery.final_decision(outputs.is_execution_pass);
    let final_status = final_status(&input, &outputs, &diagnostics, decision)?;
    super::super::bridge::fields::push_bounded(
        &mut input.run.status_values,
        final_status,
        super::super::bridge::fields::MAX_JOB_REFS,
        STATUSES_LABEL,
    )?;
    let result_checks = super::super::bridge::fields::checks_with_extra(&input.delivery.checks, &[
        ("loopback-execution-verifier", super::super::bridge::fields::status(input.run.execution.is_some())),
        ("executed-on-target-state", super::super::bridge::fields::status(outputs.is_execution_pass)),
        (
            "result-output-binding",
            super::super::bridge::fields::status(decision != "pass" || !outputs.output_refs.is_empty()),
        ),
        ("resource-accounting", super::super::bridge::fields::status(!input.request.resource_refs.is_empty())),
        ("live-unrecorded-diagnostic", super::super::bridge::fields::status(decision != "non-replayable")),
    ]);
    let verdict = Verdict {
        decision,
        outputs: &outputs,
        diagnostics: &diagnostics,
        checks: &result_checks,
    };
    let result = worker_result(&input, &verdict)?;
    let receipt_value = worker_receipt(&input, &verdict, &result)?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!input.run.status_values.is_empty());
    let execution = JobWorkerExecution {
        request: Some(input.request),
        assignment_value: input.assignment_value,
        status_values: input.run.status_values,
        result,
        receipt_ref,
        receipt_value,
        execution: input.run.execution,
    };
    if let Some(ledger_root) = input.input.ledger_root {
        import_worker_artifacts(ledger_root, &execution)?;
    }
    Ok(execution)
}

fn final_status(
    input: &FinishDeliveryInput<'_>,
    outputs: &WorkerOutputs,
    diagnostics: &[String],
    decision: &str,
) -> super::super::Result<super::super::IoValue> {
    let state = match decision {
        "pass" => "completed",
        "non-replayable" => "non-replayable",
        _ => "denied",
    };
    status_value(WorkerStatusInput {
        request: &input.request,
        delivery: binding(input.input.delivery),
        state,
        execution_receipt_ref: outputs.execution_receipt_ref.as_deref(),
        diagnostics,
        checks: &[(
            "no-stage-execution-on-deny",
            super::super::bridge::fields::status(!input.delivery.is_preliminary_pass || outputs.is_execution_pass),
        )],
    })
}

fn worker_result(
    input: &FinishDeliveryInput<'_>,
    verdict: &Verdict<'_>,
) -> super::super::Result<super::super::JobWorkerResult> {
    let value =
        molten_job_dag_core::delegation::worker_result_value(molten_job_dag_core::delegation::WorkerResultValueInput {
            decision: verdict.decision,
            request: &input.request,
            execution_receipt_ref: verdict.outputs.execution_receipt_ref.as_deref(),
            output_refs: &verdict.outputs.output_refs,
            stage_receipt_refs: &verdict.outputs.stage_receipt_refs,
            resource_receipt_refs: &verdict.outputs.resource_receipt_refs,
            delivery_log_ref: input.delivery.delivery_log_ref.as_deref(),
            diagnostics: verdict.diagnostics,
            checks: verdict.checks,
        })
        .map_err(super::super::bridge::convert::denied)?;
    super::super::parse_job_worker_result_value(&super::super::bridge::convert::shell(value)?)
}

fn worker_receipt(
    input: &FinishDeliveryInput<'_>,
    verdict: &Verdict<'_>,
    result: &super::super::JobWorkerResult,
) -> super::super::Result<super::super::IoValue> {
    let status_refs = input
        .run
        .status_values
        .iter()
        .map(crate::codec::canonical_hash)
        .collect::<super::super::Result<Vec<_>>>()?;
    let receipt_checks = super::super::bridge::fields::checks_with_extra(verdict.checks, &[
        ("assignment-bound", "pass"),
        ("status-log-bound", "pass"),
        ("worker-result-bound", "pass"),
        ("transport-is-not-authority", "pass"),
    ]);
    let value = molten_job_dag_core::delegation::worker_receipt_value(
        molten_job_dag_core::delegation::WorkerReceiptValueInput {
            decision: verdict.decision,
            request: Some(&input.request),
            assignment_ref: &input.assignment_ref,
            status_refs: &status_refs,
            result_ref: &result.result_ref,
            execution_receipt_ref: verdict.outputs.execution_receipt_ref.as_deref(),
            delivery_log_ref: input.delivery.delivery_log_ref.as_deref(),
            diagnostics: verdict.diagnostics,
            checks: &receipt_checks,
        },
    )
    .map_err(super::super::bridge::convert::denied)?;
    debug_assert_eq!(status_refs.len(), input.run.status_values.len());
    debug_assert!(!receipt_checks.is_empty());
    super::super::bridge::convert::shell(value)
}

/// Imports the assignment, every status, the result and the receipt, in that order.
fn import_worker_artifacts(
    ledger_root: &super::super::FilePath,
    execution: &JobWorkerExecution,
) -> super::super::Result<()> {
    crate::journal::import_artifact(ledger_root, &execution.assignment_value)?;
    for status_value in &execution.status_values {
        crate::journal::import_artifact(ledger_root, status_value)?;
    }
    crate::journal::import_artifact(ledger_root, &execution.result.value)?;
    crate::journal::import_artifact(ledger_root, &execution.receipt_value)?;
    Ok(())
}
