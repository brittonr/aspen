//! Index mapping, oracle ordering, and dependency indices.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Sorted node ids, their index map, and the sorted index pairs of every edge.
pub(super) struct GraphIndex {
    pub(super) node_ids: Vec<String>,
    pub(super) node_index: alloc::collections::BTreeMap<String, u64>,
    pub(super) edges: Vec<(u64, u64)>,
}

fn node_position(
    node_index: &alloc::collections::BTreeMap<String, u64>,
    node_id: &str,
    direction: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<u64> {
    node_index
        .get(node_id)
        .copied()
        .ok_or_else(|| WorkflowError::rejected(format!("trellis edge {} unknown node {node_id}", direction.as_str())))
}

pub(super) fn index_graph<V>(nodes: &[StageNode<V>], edges: &[StageEdge]) -> Result<GraphIndex> {
    ensure_count_at_most(nodes.len(), MAX_JOB_NODES, "trellis nodes")?;
    ensure_count_at_most(edges.len(), MAX_JOB_EDGES, "trellis edges")?;
    let mut node_ids = Vec::with_capacity(nodes.len());
    for node in nodes {
        push_bounded(&mut node_ids, node.id.clone(), MAX_JOB_NODES, "trellis node ids")?;
    }
    node_ids.sort();
    node_ids.dedup();
    if node_ids.len() != nodes.len() {
        return Err(WorkflowError::rejected("job dag has duplicate node ids before trellis mapping"));
    }
    let mut node_index = alloc::collections::BTreeMap::new();
    for (index, node) in node_ids.iter().enumerate() {
        let position = count_as_u64(index, "trellis node index")?;
        insert_bounded(&mut node_index, (node.clone(), position), MAX_JOB_NODES, "trellis node index")?;
    }
    let mut mapped_edges = Vec::with_capacity(edges.len());
    for edge in edges {
        let from = node_position(&node_index, &edge.from_node, molten_preserves_core::view::FieldLabel("from"))?;
        let to = node_position(&node_index, &edge.to_node, molten_preserves_core::view::FieldLabel("to"))?;
        push_bounded(&mut mapped_edges, (from, to), MAX_JOB_EDGES, "trellis edges")?;
    }
    mapped_edges.sort();
    debug_assert_eq!(node_index.len(), node_ids.len());
    debug_assert_eq!(mapped_edges.len(), edges.len());
    Ok(GraphIndex {
        node_ids,
        node_index,
        edges: mapped_edges,
    })
}

fn node_at(node_ids: &[String], index: u64) -> Option<&String> {
    usize::try_from(index).ok().and_then(|index| node_ids.get(index))
}

/// The oracle's order as node ids, refused when cyclic or when the oracle rejects its own order.
pub(super) fn ordered_ids(mapping: &GraphIndex, oracle: &impl DependencyOracle) -> Result<Vec<String>> {
    let node_count = count_as_u64(mapping.node_ids.len(), "trellis node count")?;
    let Some(order_indices) = oracle.topological_order(&mapping.edges, node_count) else {
        return Err(WorkflowError::rejected("trellis topo_sort rejected cyclic job dag"));
    };
    if !oracle.is_topological_order(&mapping.edges, node_count, &order_indices) {
        return Err(WorkflowError::rejected("trellis topo_sort produced invalid job order"));
    }
    let mut order_ids = Vec::with_capacity(order_indices.len());
    for index in &order_indices {
        let node_id = node_at(&mapping.node_ids, *index)
            .ok_or_else(|| WorkflowError::rejected(format!("trellis topo index {index} outside node set")))?;
        push_bounded(&mut order_ids, node_id.clone(), MAX_JOB_NODES, "trellis order ids")?;
    }
    Ok(order_ids)
}

fn incoming_counts(edges: &[(u64, u64)], node_count: usize) -> Result<Vec<usize>> {
    ensure_count_at_most(node_count, MAX_JOB_NODES, "trellis incoming nodes")?;
    let mut counts = vec![0_usize; node_count];
    for (_, to) in edges {
        let count = usize::try_from(*to)
            .ok()
            .and_then(|to| counts.get_mut(to))
            .ok_or_else(|| WorkflowError::rejected(format!("trellis edge target {to} outside node set")))?;
        *count = count
            .checked_add(1)
            .ok_or_else(|| WorkflowError::rejected("trellis incoming edge count overflow"))?;
        ensure_count_at_most(*count, MAX_JOB_EDGES, "trellis incoming edges")?;
    }
    Ok(counts)
}

/// Each node's sorted, distinct dependency indices.
pub(super) fn dependency_index_map(mapping: &GraphIndex) -> Result<alloc::collections::BTreeMap<String, Vec<u64>>> {
    let counts = incoming_counts(&mapping.edges, mapping.node_ids.len())?;
    ensure_count_at_most(mapping.node_ids.len(), MAX_JOB_NODES, "trellis dependency index")?;
    let mut dependency_indices: alloc::collections::BTreeMap<String, Vec<u64>> = mapping
        .node_ids
        .iter()
        .zip(counts)
        .map(|(node_id, count)| (node_id.clone(), Vec::with_capacity(count)))
        .collect();
    for (from, to) in &mapping.edges {
        let to_node = node_at(&mapping.node_ids, *to)
            .ok_or_else(|| WorkflowError::rejected(format!("trellis dependency index {to} outside node set")))?;
        let dependency_values = dependency_indices
            .get_mut(to_node)
            .ok_or_else(|| WorkflowError::rejected(format!("dependency vector missing for {to_node}")))?;
        push_bounded(dependency_values, *from, MAX_JOB_EDGES, "trellis dependency refs")?;
    }
    for deps in dependency_indices.values_mut() {
        deps.sort_unstable();
        deps.dedup();
    }
    debug_assert_eq!(dependency_indices.len(), mapping.node_ids.len());
    debug_assert_eq!(mapping.node_index.len(), mapping.node_ids.len());
    Ok(dependency_indices)
}
