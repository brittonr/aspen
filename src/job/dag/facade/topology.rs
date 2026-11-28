//! `IOValue` faces of the kernel's job graph builders and parsers, and the Trellis-ordered plan the
//! shell runs and admits stages in.

type Kernel = molten_job_dag_core::denial::JobDagError;

fn denied(error: Kernel) -> super::MoltenError {
    super::convert::denied(error)
}

pub fn job_node_value(input: super::NodeValueInput<'_>) -> super::Result<super::IoValue> {
    let input = input.map_values(&mut |config| super::convert::packed(&config))?;
    let value = molten_job_dag_core::graph::job_node_value(input, &super::ports::ValueOrder).map_err(denied)?;
    super::convert::shell(value)
}

pub fn job_edge_value(input: super::EdgeValueInput<'_>) -> super::Result<super::IoValue> {
    super::convert::shell(molten_job_dag_core::graph::job_edge_value(input).map_err(denied)?)
}

pub fn job_dag_value(input: super::DagValueInput<'_>) -> super::Result<super::IoValue> {
    let input = input.map_values(&mut |value| super::convert::packed(&value))?;
    super::convert::shell(molten_job_dag_core::graph::job_dag_value(input).map_err(denied)?)
}

pub fn builtin_stage_operation_value(operation: &str) -> super::Result<super::IoValue> {
    super::convert::shell(molten_job_dag_core::graph::builtin_stage_operation_value(operation).map_err(denied)?)
}

pub fn builtin_stage_operation_ref(operation: &str) -> super::Result<String> {
    molten_job_dag_core::graph::builtin_stage_operation_ref(operation).map_err(denied)
}

/// Parse and admit a `job-dag-v1` or selected-sequence graph under Trellis ordering and the
/// selected-sequence registry, naming any ambient stage-config token in value order.
pub fn parse_job_dag_value(value: &super::IoValue) -> super::Result<super::JobDag> {
    let packed = super::convert::packed(value)?;
    let dag = molten_job_dag_core::graph::parse_job_dag_value(
        &packed,
        &super::ports::Trellis,
        &super::ports::SelectedRegistry,
        &super::ports::ValueOrder,
    )
    .map_err(denied)?;
    dag.map_values(&mut super::convert::shell)
}

/// A parsed graph as the kernel's packed graph.
pub(super) fn packed_dag(dag: &super::JobDag) -> super::Result<molten_job_dag_core::graph::JobDag> {
    dag.clone().map_values(&mut |value| super::convert::packed(&value))
}

/// The Trellis-checked execution plan with each node's host index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TrellisExecutionPlan {
    pub(super) kernel: molten_job_dag_core::ordering::ExecutionPlan,
    pub(super) node_index: super::OrderedMap<String, usize>,
}

fn host_index(entry: (&String, &u64)) -> super::Result<(String, usize)> {
    let index = usize::try_from(*entry.1)
        .map_err(|error| super::MoltenError::invalid_harness(format!("trellis node index out of range: {error}")))?;
    Ok((entry.0.clone(), index))
}

pub(super) fn trellis_execution_plan(
    nodes: &[super::JobNode],
    edges: &[super::JobEdge],
) -> super::Result<TrellisExecutionPlan> {
    let kernel = molten_job_dag_core::ordering::execution_plan(nodes, edges, &super::ports::Trellis).map_err(denied)?;
    let node_index = kernel.node_index.iter().map(host_index).collect::<super::Result<_>>()?;
    Ok(TrellisExecutionPlan { kernel, node_index })
}

/// Whether Trellis's readiness checks admit `node_id` after the `completed` indices.
pub(super) fn dependencies_ready(plan: &TrellisExecutionPlan, node_id: &str, completed: &[u64]) -> bool {
    molten_job_dag_core::ordering::dependencies_ready(&plan.kernel, node_id, completed, &super::ports::Trellis)
}

/// The inputs of `node` along its incoming edges.
pub(super) fn gather_inputs(
    node: &super::JobNode,
    edges: &[super::JobEdge],
    outputs_by_index: &[Option<Vec<super::IoValue>>],
    plan: &TrellisExecutionPlan,
) -> super::Result<Vec<super::IoValue>> {
    molten_job_dag_core::ordering::gather_inputs(node, edges, outputs_by_index, &plan.kernel).map_err(denied)
}

/// The distinct policy refs of the graph, the request, and optionally one node.
pub(super) fn combined_policy_refs(
    dag: &super::JobDag,
    request: &super::JobOutputRequest,
    node: Option<&super::JobNode>,
) -> Vec<String> {
    molten_job_dag_core::ordering::combined_policy_refs(dag, &request.policy_refs, node)
}
