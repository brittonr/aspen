//! Loopback execution on target state: an execution request runs the target graph only when its
//! admission receipt binds it and every target-side check passes; either way the outcome is a
//! canonical `job-execution-receipt-v1`.

#[derive(Debug, Clone, Copy)]
pub struct ExecutionLoopbackInput<'a> {
    pub target_registry: &'a super::super::FilePath,
    pub storage_root: &'a super::super::FilePath,
    pub cache_root: &'a super::super::FilePath,
    pub chunk_root: &'a super::super::FilePath,
    pub admission_receipt_value: &'a super::super::IoValue,
    pub request_value: &'a super::super::IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobExecutionLoopback {
    pub receipt_ref: String,
    pub request: super::super::JobExecutionRequest,
    pub admission: super::super::JobAdmissionReceipt,
    pub run: Option<super::super::JobRun>,
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub receipt_value: super::super::IoValue,
}

type Checks = Vec<(&'static str, &'static str)>;

const NO_STAGE_EXECUTION_ON_DENY: (&str, &str) = ("no-stage-execution-on-deny", "pass");
const MISSING_TARGET_CHECKS: [(&str, &str); 2] = [("target-job-present", "fail"), NO_STAGE_EXECUTION_ON_DENY];
const PASS_CHECKS: [(&str, &str); 3] = [
    ("executed-on-target-state", "pass"),
    ("stage-receipts-bound", "pass"),
    ("output-refs-bound", "pass"),
];

/// An execution request and its admission receipt with the binding and readiness checks so far.
struct Vetted {
    request: super::super::JobExecutionRequest,
    admission: super::super::JobAdmissionReceipt,
    diagnostics: Vec<String>,
    checks: Checks,
}

/// Parse the request and admission receipt and check that the receipt binds the request and is
/// ready for execution.
fn vet(
    request_value: &super::super::IoValue,
    admission_receipt_value: &super::super::IoValue,
) -> super::super::Result<Vetted> {
    let request = super::super::parse_job_execution_request_value(request_value)?;
    let admission = super::super::parse_job_admission_receipt_value(admission_receipt_value)?;
    let mut diagnostics = Vec::new();
    let mut checks = Vec::new();
    molten_job_dag_core::outcomes::check_receipt_bindings(&request, &admission, &mut diagnostics, &mut checks);
    molten_job_dag_core::outcomes::check_admission_readiness(&admission, &mut diagnostics, &mut checks);
    Ok(Vetted {
        request,
        admission,
        diagnostics,
        checks,
    })
}

fn has_failed_check(checks: &[(&'static str, &'static str)]) -> bool {
    checks.iter().any(|(_, status)| *status != "pass")
}

/// The deny result when the target graph cannot be read.
fn missing_target(mut vetted: Vetted, error: &super::super::Failure) -> super::super::Result<JobExecutionLoopback> {
    vetted.diagnostics.push(format!("target job unavailable before execution: {error}"));
    deny_result(vetted, &MISSING_TARGET_CHECKS)
}

pub fn execution_loopback(input: ExecutionLoopbackInput<'_>) -> super::super::Result<JobExecutionLoopback> {
    let mut vetted = vet(input.request_value, input.admission_receipt_value)?;
    let dag = match super::super::read_job_dag(input.target_registry, &vetted.request.job_ref) {
        Ok(dag) => dag,
        Err(error) => return missing_target(vetted, &error),
    };
    super::super::bridge::fields::push_check(&mut vetted.checks, "target-job-present", true);
    let selection = super::super::launch::targeting::SelectionInput {
        target_registry: input.target_registry,
        request: &vetted.request,
        admission: &vetted.admission,
        dag: &dag,
    };
    super::super::launch::targeting::check_target_selection(selection, &mut vetted.diagnostics, &mut vetted.checks)?;
    if has_failed_check(&vetted.checks) {
        return deny_result(vetted, &[NO_STAGE_EXECUTION_ON_DENY]);
    }
    debug_assert!(!has_failed_check(&vetted.checks));
    debug_assert!(!dag.job_ref.is_empty());
    let run = super::super::run_job_dag(&dag, &super::super::JobRunOptions {
        registry_root: input.target_registry,
        storage_root: input.storage_root,
        cache_root: input.cache_root,
        chunk_root: input.chunk_root,
        ledger_root: None,
        output_request: None,
    })?;
    pass_result(vetted, run)
}

pub fn execution_loopback_with_node_state(
    state_root: &crate::node_state::DirectoryRoot,
    admission_receipt_value: &super::super::IoValue,
    request_value: &super::super::IoValue,
) -> super::super::Result<JobExecutionLoopback> {
    let target_registry = state_root.artifact_store()?;
    let chunk_root = state_root.chunk_store()?;
    let mut vetted = vet(request_value, admission_receipt_value)?;
    let dag = match super::super::read_job_dag_with_root(&target_registry, &vetted.request.job_ref) {
        Ok(dag) => dag,
        Err(error) => return missing_target(vetted, &error),
    };
    super::super::bridge::fields::push_check(&mut vetted.checks, "target-job-present", true);
    let selection = super::super::launch::targeting::SelectionInput {
        target_registry: &target_registry,
        request: &vetted.request,
        admission: &vetted.admission,
        dag: &dag,
    };
    super::super::launch::targeting::check_target_selection_with_root(
        selection,
        &mut vetted.diagnostics,
        &mut vetted.checks,
    )?;
    if has_failed_check(&vetted.checks) {
        return deny_result(vetted, &[NO_STAGE_EXECUTION_ON_DENY]);
    }
    debug_assert!(!has_failed_check(&vetted.checks));
    debug_assert!(!dag.job_ref.is_empty());
    let options = super::super::runner::pipeline::CapabilityJobRunOptions {
        chunk_root: &chunk_root,
    };
    let run = super::super::runner::pipeline::run_job_dag_with_capabilities(&dag, &options)?;
    pass_result(vetted, run)
}

/// The canonical execution receipt as a shell value.
fn execution_receipt_value(
    input: molten_job_dag_core::outcomes::ExecutionReceiptValueInput<'_, super::super::IoValue>,
) -> super::super::Result<super::super::IoValue> {
    let receipt =
        molten_job_dag_core::outcomes::execution_receipt_value(input).map_err(super::super::bridge::convert::denied)?;
    super::super::bridge::convert::shell(receipt)
}

fn deny_result(
    vetted: Vetted,
    extra_checks: &[(&'static str, &'static str)],
) -> super::super::Result<JobExecutionLoopback> {
    let receipt_value = execution_receipt_value(molten_job_dag_core::outcomes::ExecutionReceiptValueInput {
        decision: "deny",
        request: &vetted.request,
        admission: &vetted.admission,
        stage_receipt_refs: &[],
        output_refs: &[],
        run_receipt_refs: &[],
        diagnostics: &vetted.diagnostics,
        checks: &super::super::bridge::fields::checks_with_extra(&vetted.checks, extra_checks),
    })?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!extra_checks.is_empty());
    Ok(JobExecutionLoopback {
        receipt_ref,
        request: vetted.request,
        admission: vetted.admission,
        run: None,
        decision: "deny".to_string(),
        diagnostics: vetted.diagnostics,
        receipt_value,
    })
}

fn pass_result(vetted: Vetted, run: super::super::JobRun) -> super::super::Result<JobExecutionLoopback> {
    let run_receipt_ref = crate::codec::canonical_hash(&run.receipt_value)?;
    let receipt_value = execution_receipt_value(molten_job_dag_core::outcomes::ExecutionReceiptValueInput {
        decision: "pass",
        request: &vetted.request,
        admission: &vetted.admission,
        stage_receipt_refs: &run.stage_receipt_refs,
        output_refs: &run.output_refs,
        run_receipt_refs: std::slice::from_ref(&run_receipt_ref),
        diagnostics: &vetted.diagnostics,
        checks: &super::super::bridge::fields::checks_with_extra(&vetted.checks, &PASS_CHECKS),
    })?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!run_receipt_ref.is_empty());
    Ok(JobExecutionLoopback {
        receipt_ref,
        request: vetted.request,
        admission: vetted.admission,
        run: Some(run),
        decision: "pass".to_string(),
        diagnostics: vetted.diagnostics,
        receipt_value,
    })
}
