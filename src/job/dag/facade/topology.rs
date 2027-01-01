//! `IOValue` faces of the kernel's job graph builders and parsers, and the Trellis-ordered plan the
//! shell runs and admits stages in.

type Kernel = molten_job_dag_core::denial::WorkflowError;

fn denied(error: Kernel) -> super::super::MoltenError {
    super::super::bridge::convert::denied(error)
}

pub fn job_node_value(input: super::super::NodeValueInput<'_>) -> super::super::Result<super::super::IoValue> {
    let input = input.map_values(&mut |config| super::super::bridge::convert::packed(&config))?;
    let value = molten_job_dag_core::graph::stage_node_value(input, &super::super::bridge::ports::ValueOrder)
        .map_err(denied)?;
    super::super::bridge::convert::shell(value)
}

pub fn job_edge_value(input: super::super::EdgeValueInput<'_>) -> super::super::Result<super::super::IoValue> {
    super::super::bridge::convert::shell(molten_job_dag_core::graph::stage_edge_value(input).map_err(denied)?)
}

pub fn job_dag_value(input: super::super::DagValueInput<'_>) -> super::super::Result<super::super::IoValue> {
    let input = input.map_values(&mut |value| super::super::bridge::convert::packed(&value))?;
    super::super::bridge::convert::shell(molten_job_dag_core::graph::workflow_value(input).map_err(denied)?)
}

pub fn builtin_stage_operation_value(operation: &str) -> super::super::Result<super::super::IoValue> {
    super::super::bridge::convert::shell(
        molten_job_dag_core::graph::builtin_stage_operation_value(operation).map_err(denied)?,
    )
}

pub fn builtin_stage_operation_ref(operation: &str) -> super::super::Result<String> {
    molten_job_dag_core::graph::builtin_stage_operation_ref(operation).map_err(denied)
}

/// Parse and admit a `job-dag-v1` or selected-sequence graph under Trellis ordering and the
/// selected-sequence registry, naming any ambient stage-config token in value order.
pub fn parse_job_dag_value(value: &super::super::IoValue) -> super::super::Result<super::super::JobDag> {
    let packed = super::super::bridge::convert::packed(value)?;
    let dag = molten_job_dag_core::graph::parse_workflow_value(
        &packed,
        &super::super::bridge::ports::Trellis,
        &super::super::bridge::ports::SelectedRegistry,
        &super::super::bridge::ports::ValueOrder,
    )
    .map_err(denied)?;
    dag.map_values(&mut super::super::bridge::convert::shell)
}

/// A parsed graph as the kernel's packed graph.
pub(in super::super) fn packed_dag(
    dag: &super::super::JobDag,
) -> super::super::Result<molten_job_dag_core::graph::WorkflowTopology> {
    dag.clone().map_values(&mut |value| super::super::bridge::convert::packed(&value))
}

/// The Trellis-checked execution plan with each node's host index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct TrellisExecutionPlan {
    pub(in super::super) kernel: molten_job_dag_core::ordering::ExecutionPlan,
    pub(in super::super) node_index: super::super::OrderedMap<String, usize>,
}

fn host_index(entry: (&String, &u64)) -> super::super::Result<(String, usize)> {
    let index = usize::try_from(*entry.1).map_err(|error| {
        super::super::MoltenError::invalid_harness(format!("trellis node index out of range: {error}"))
    })?;
    Ok((entry.0.clone(), index))
}

pub(in super::super) fn trellis_execution_plan(
    nodes: &[super::super::JobNode],
    edges: &[super::super::StageEdge],
) -> super::super::Result<TrellisExecutionPlan> {
    let kernel = molten_job_dag_core::ordering::execution_plan(nodes, edges, &super::super::bridge::ports::Trellis)
        .map_err(denied)?;
    let node_index = kernel.node_index.iter().map(host_index).collect::<super::super::Result<_>>()?;
    Ok(TrellisExecutionPlan { kernel, node_index })
}

/// Whether Trellis's readiness checks admit `node_id` after the `completed` indices.
pub(in super::super) fn dependencies_ready(plan: &TrellisExecutionPlan, node_id: &str, completed: &[u64]) -> bool {
    molten_job_dag_core::ordering::dependencies_ready(
        &plan.kernel,
        node_id,
        completed,
        &super::super::bridge::ports::Trellis,
    )
}

/// The inputs of `node` along its incoming edges.
pub(in super::super) fn gather_inputs(
    node: &super::super::JobNode,
    edges: &[super::super::StageEdge],
    outputs_by_index: &[Option<Vec<super::super::IoValue>>],
    plan: &TrellisExecutionPlan,
) -> super::super::Result<Vec<super::super::IoValue>> {
    molten_job_dag_core::ordering::gather_inputs(node, edges, outputs_by_index, &plan.kernel).map_err(denied)
}

/// The distinct policy refs of the graph, the request, and optionally one node.
pub(in super::super) fn combined_policy_refs(
    dag: &super::super::JobDag,
    request: &super::super::JobOutputRequest,
    node: Option<&super::super::JobNode>,
) -> Vec<String> {
    molten_job_dag_core::ordering::combined_policy_refs(dag, &request.policy_refs, node)
}
