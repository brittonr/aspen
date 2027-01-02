//! Running a job graph locally: every stage in Trellis order, each stage's outputs published by
//! node index for its dependents, and one run receipt over the stage receipts and final outputs.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRunOptions<'a> {
    pub registry_root: &'a super::super::FilePath,
    pub storage_root: &'a super::super::FilePath,
    pub cache_root: &'a super::super::FilePath,
    pub chunk_root: &'a super::super::FilePath,
    pub ledger_root: Option<&'a super::super::FilePath>,
    pub output_request: Option<super::super::IoValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRun {
    pub job_ref: String,
    pub request_ref: String,
    pub stage_receipt_refs: Vec<String>,
    pub output_refs: Vec<String>,
    pub output_value: super::super::IoValue,
    pub receipt_value: super::super::IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobStageRun {
    pub node_id: String,
    pub output_values: Vec<super::super::IoValue>,
    pub output_refs: Vec<String>,
    pub receipt_value: super::super::IoValue,
}

/// Options of a run under capability-rooted node state: chunks only, no cache or ledger.
pub(in super::super) struct CapabilityJobRunOptions<'a> {
    pub(in super::super) chunk_root: &'a crate::blocks::CapabilityChunkRoot,
}

/// The stage receipts and the outputs of every executed node, by node index.
struct RunStages {
    receipt_refs: Vec<String>,
    outputs_by_index: Vec<Option<Vec<super::super::IoValue>>>,
    output_refs_by_index: Vec<Option<Vec<String>>>,
    completed_indices: Vec<u64>,
}

/// How a run executes one stage and where it imports receipts.
struct RunMode<'a, F> {
    output_request: Option<&'a super::super::IoValue>,
    ledger_root: Option<&'a super::super::FilePath>,
    stage: F,
}

pub fn run_job_dag_value(value: &super::super::IoValue, options: &JobRunOptions<'_>) -> super::super::Result<JobRun> {
    let dag = super::super::parse_job_dag_value(value)?;
    run_job_dag(&dag, options)
}

pub fn run_job_dag(dag: &super::super::JobDag, options: &JobRunOptions<'_>) -> super::super::Result<JobRun> {
    run_with(dag, RunMode {
        output_request: options.output_request.as_ref(),
        ledger_root: options.ledger_root,
        stage: |request: &super::super::JobOutputRequest,
                node: &super::super::JobNode,
                inputs: &[super::super::IoValue]| {
            super::super::runner::caching::run_stage_with_cache(dag, request, node, inputs, options)
        },
    })
}

pub(in super::super) fn run_job_dag_with_capabilities(
    dag: &super::super::JobDag,
    options: &CapabilityJobRunOptions<'_>,
) -> super::super::Result<JobRun> {
    run_with(dag, RunMode {
        output_request: None,
        ledger_root: None,
        stage: |request: &super::super::JobOutputRequest,
                node: &super::super::JobNode,
                inputs: &[super::super::IoValue]| {
            super::super::runner::operators::execute_stage_with_capabilities(dag, request, node, inputs, options)
        },
    })
}

fn run_with<F>(dag: &super::super::JobDag, mut mode: RunMode<'_, F>) -> super::super::Result<JobRun>
where F: FnMut(
        &super::super::JobOutputRequest,
        &super::super::JobNode,
        &[super::super::IoValue],
    ) -> super::super::Result<JobStageRun> {
    super::super::steer::validate_selected_current(dag)?;
    let request = super::super::inspect::framing::request_for_dag(dag, mode.output_request)?;
    super::super::bridge::fields::ensure_count_at_most(
        dag.nodes.len(),
        super::super::bridge::fields::CountLimit(super::super::bridge::fields::MAX_JOB_NODES),
        "job run nodes",
    )?;
    super::super::bridge::fields::ensure_count_at_most(
        dag.edges.len(),
        super::super::bridge::fields::CountLimit(super::super::bridge::fields::MAX_JOB_EDGES),
        "job run edges",
    )?;
    let plan = super::super::facade::topology::trellis_execution_plan(&dag.nodes, &dag.edges)?;
    let stages = run_stages(dag, &request, &plan, &mut mode)?;
    let finish = super::super::runner::completion::complete_run(super::super::runner::completion::CompleteInput {
        dag,
        request: &request,
        plan: &plan,
        outputs_by_index: &stages.outputs_by_index,
        output_refs_by_index: &stages.output_refs_by_index,
        stage_receipt_refs: &stages.receipt_refs,
    })?;
    if let Some(ledger_root) = mode.ledger_root {
        crate::journal::import_artifact(ledger_root, &finish.receipt_value)?;
    }
    debug_assert_eq!(stages.receipt_refs.len(), plan.kernel.order_ids.len());
    debug_assert!(!finish.output_refs.is_empty());
    Ok(JobRun {
        job_ref: dag.job_ref.clone(),
        request_ref: request.request_ref,
        stage_receipt_refs: stages.receipt_refs,
        output_refs: finish.output_refs,
        output_value: finish.output_value,
        receipt_value: finish.receipt_value,
    })
}

fn run_stages<F>(
    dag: &super::super::JobDag,
    request: &super::super::JobOutputRequest,
    plan: &super::super::facade::topology::TrellisExecutionPlan,
    mode: &mut RunMode<'_, F>,
) -> super::super::Result<RunStages>
where
    F: FnMut(
        &super::super::JobOutputRequest,
        &super::super::JobNode,
        &[super::super::IoValue],
    ) -> super::super::Result<JobStageRun>,
{
    let mut stages = RunStages {
        receipt_refs: Vec::with_capacity(plan.kernel.order_ids.len()),
        outputs_by_index: vec![None; dag.nodes.len()],
        output_refs_by_index: vec![None; dag.nodes.len()],
        completed_indices: Vec::with_capacity(plan.kernel.order_ids.len()),
    };
    for node_id in &plan.kernel.order_ids {
        if !super::super::facade::topology::dependencies_ready(plan, node_id, &stages.completed_indices) {
            return Err(super::super::Failure::invalid_harness(format!(
                "trellis dependency readiness failed for job node {node_id}"
            )));
        }
        let node = super::super::bridge::fields::find_job_node(&dag.nodes, node_id)?;
        let inputs = stage_inputs(dag, node, &stages.outputs_by_index, plan)?;
        let stage = (mode.stage)(request, node, &inputs)?;
        let receipt_ref = crate::codec::canonical_hash(&stage.receipt_value)?;
        if let Some(ledger_root) = mode.ledger_root {
            crate::journal::import_artifact(ledger_root, &stage.receipt_value)?;
        }
        record_stage(&mut stages, plan, node_id, receipt_ref, stage)?;
    }
    debug_assert_eq!(stages.receipt_refs.len(), plan.kernel.order_ids.len());
    debug_assert_eq!(stages.completed_indices.len(), plan.kernel.order_ids.len());
    Ok(stages)
}

fn stage_inputs(
    dag: &super::super::JobDag,
    node: &super::super::JobNode,
    outputs_by_index: &[Option<Vec<super::super::IoValue>>],
    plan: &super::super::facade::topology::TrellisExecutionPlan,
) -> super::super::Result<Vec<super::super::IoValue>> {
    if dag.version == super::super::SELECTED_SEQUENCE_PROFILE {
        return super::super::steer::gather_selected_inputs(node, &dag.edges, outputs_by_index, &plan.node_index);
    }
    super::super::facade::topology::gather_inputs(node, &dag.edges, outputs_by_index, plan)
}

/// Publish an executed stage's receipt and outputs under its node index and mark it complete.
fn record_stage(
    stages: &mut RunStages,
    plan: &super::super::facade::topology::TrellisExecutionPlan,
    node_id: &str,
    receipt_ref: String,
    stage: JobStageRun,
) -> super::super::Result<()> {
    super::super::bridge::fields::ensure_count_at_most(
        stage.output_refs.len(),
        super::super::bridge::fields::CountLimit(super::super::bridge::fields::MAX_JOB_REFS),
        "job stage output refs",
    )?;
    super::super::bridge::fields::ensure_count_at_most(
        stage.output_values.len(),
        super::super::bridge::fields::CountLimit(super::super::bridge::fields::MAX_JOB_STAGE_VALUES),
        "job stage output values",
    )?;
    super::super::bridge::fields::push_bounded(
        &mut stages.receipt_refs,
        receipt_ref,
        super::super::bridge::fields::MAX_JOB_NODES,
        "job stage receipt refs",
    )?;
    let node_index = *plan
        .node_index
        .get(node_id)
        .ok_or_else(|| super::super::Failure::invalid_harness(format!("trellis node index missing for {node_id}")))?;
    let output_refs_slot = stages.output_refs_by_index.get_mut(node_index).ok_or_else(|| {
        super::super::Failure::invalid_harness(format!("job output refs index {node_index} outside node set"))
    })?;
    *output_refs_slot = Some(stage.output_refs);
    let output_slot = stages.outputs_by_index.get_mut(node_index).ok_or_else(|| {
        super::super::Failure::invalid_harness(format!("job output index {node_index} outside node set"))
    })?;
    *output_slot = Some(stage.output_values);
    debug_assert!(node_index < stages.outputs_by_index.len());
    debug_assert!(!node_id.is_empty());
    super::super::bridge::fields::push_bounded(
        &mut stages.completed_indices,
        super::super::bridge::fields::usize_to_u64(node_index, "trellis completed node index")?,
        super::super::bridge::fields::MAX_JOB_NODES,
        "trellis completed node indices",
    )
}
