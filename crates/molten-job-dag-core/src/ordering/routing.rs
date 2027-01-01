//! Output routing between stages: inputs gathered along edges, sink nodes, and dependency ids.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The node with id `node_id`.
pub fn find_stage_node<'a, V>(nodes: &'a [StageNode<V>], node_id: &str) -> Result<&'a StageNode<V>> {
    nodes
        .iter()
        .find(|node| node.id == node_id)
        .ok_or_else(|| WorkflowError::rejected(format!("job node {node_id} missing from node set")))
}

/// The outputs a completed stage published, by its canonical index.
pub fn indexed_stage_outputs<'a, V>(
    outputs_by_index: &'a [Option<Vec<V>>],
    node_index: &alloc::collections::BTreeMap<String, u64>,
    node_id: &str,
) -> Result<&'a Vec<V>> {
    let from_index = *node_index
        .get(node_id)
        .ok_or_else(|| WorkflowError::rejected(format!("job edge input from {node_id} lacks node index")))?;
    usize::try_from(from_index)
        .ok()
        .and_then(|index| outputs_by_index.get(index))
        .and_then(Option::as_ref)
        .ok_or_else(|| WorkflowError::rejected(format!("job edge input from {node_id} not available")))
}

fn edge_route_key(edge: &StageEdge) -> (&String, &String, &String) {
    (&edge.to_port, &edge.from_node, &edge.from_port)
}

/// The inputs of `node`: every producer's outputs along its incoming edges, ordered by
/// (to-port, from-node, from-port).
pub fn gather_inputs<V: Clone>(
    node: &StageNode<V>,
    edges: &[StageEdge],
    outputs_by_index: &[Option<Vec<V>>],
    plan: &ExecutionPlan,
) -> Result<Vec<V>> {
    ensure_count_at_most(edges.len(), MAX_JOB_EDGES, "job input edges")?;
    let mut incoming = Vec::with_capacity(edges.len());
    for edge in edges.iter().filter(|edge| edge.to_node == node.id) {
        push_bounded(&mut incoming, edge, MAX_JOB_EDGES, "job incoming edges")?;
    }
    incoming.sort_by(|left, right| edge_route_key(left).cmp(&edge_route_key(right)));
    let mut value_count = 0_u64;
    for edge in &incoming {
        let from_values = indexed_stage_outputs(outputs_by_index, &plan.node_index, &edge.from_node)?;
        value_count = checked_count_sum((value_count, from_values.len()), MAX_JOB_STAGE_VALUES, "job input values")?;
    }
    let mut values = Vec::new();
    for edge in incoming {
        let from_values = indexed_stage_outputs(outputs_by_index, &plan.node_index, &edge.from_node)?;
        extend_cloned_bounded(&mut values, from_values, MAX_JOB_STAGE_VALUES, "job input values")?;
    }
    Ok(values)
}

/// Nodes with no outgoing edge, sorted; every node when each has one.
pub fn sink_nodes<V>(dag: &WorkflowTopology<V>) -> Result<Vec<String>> {
    ensure_count_at_most(dag.nodes.len(), MAX_JOB_NODES, "job sink nodes")?;
    ensure_count_at_most(dag.edges.len(), MAX_JOB_EDGES, "job sink edges")?;
    let from = dag.edges.iter().map(|edge| edge.from_node.as_str()).collect::<alloc::collections::BTreeSet<_>>();
    let mut sinks = Vec::with_capacity(dag.nodes.len());
    for node in dag.nodes.iter().filter(|node| !from.contains(node.id.as_str())) {
        push_bounded(&mut sinks, node.id.clone(), MAX_JOB_NODES, "job sink nodes")?;
    }
    if sinks.is_empty() {
        for node in &dag.nodes {
            push_bounded(&mut sinks, node.id.clone(), MAX_JOB_NODES, "job sink nodes")?;
        }
    }
    sinks.sort();
    Ok(sinks)
}

/// The distinct policy refs of the graph, the request, and optionally one node.
pub fn combined_policy_refs<V, W>(
    dag: &WorkflowTopology<V>,
    request_policy_refs: &[String],
    node: Option<&StageNode<W>>,
) -> Vec<String> {
    let node_policy_refs = node.map_or(&[][..], |node| node.policy_refs.as_slice());
    let total_refs = dag
        .policy_refs
        .len()
        .saturating_add(request_policy_refs.len())
        .saturating_add(node_policy_refs.len());
    let mut refs = Vec::with_capacity(total_refs);
    refs.extend(dag.policy_refs.iter().cloned());
    refs.extend(request_policy_refs.iter().cloned());
    refs.extend(node_policy_refs.iter().cloned());
    sorted_unique(&refs)
}

/// The sorted node ids `node_id` depends on.
pub fn dependency_ids(plan: &ExecutionPlan, node_id: &str) -> Result<Vec<String>> {
    let deps = plan.dependency_indices.get(node_id).map_or(&[][..], Vec::as_slice);
    let mut ids = Vec::with_capacity(deps.len());
    for dep_index in deps {
        let dep_id = plan
            .node_index
            .iter()
            .find_map(|(id, index)| (index == dep_index).then(|| id.clone()))
            .ok_or_else(|| WorkflowError::rejected(format!("trellis dependency index {dep_index} has no node")))?;
        ids.push(dep_id);
    }
    ids.sort();
    Ok(ids)
}
