//! Deterministic topological planning and output routing.
//!
//! Node ids are sorted and indexed, edges are mapped to index pairs, and the order and dependency
//! readiness decisions come from a [`DependencyOracle`]. The `molten` shell binds the oracle to
//! Trellis's verified `topo_sort`, `is_topo_order`, `all_deps_satisfied`, and `unsatisfied_count`;
//! the kernel re-checks every order the oracle returns with the oracle's own
//! `is_topological_order` before trusting it.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod indices;
mod routing;

use indices::*;
pub use routing::*;

use crate::codec::*;
use crate::denial::*;
use crate::graph::*;
use crate::limits::*;

/// Topological order and dependency readiness over node indices.
pub trait DependencyOracle {
    /// A topological order of `node_count` nodes under `edges` (`from` before `to`), or `None`
    /// when the graph is cyclic.
    fn topological_order(&self, edges: &[(u64, u64)], node_count: u64) -> Option<Vec<u64>>;

    /// Whether `order` is a topological order of `node_count` nodes under `edges`.
    fn is_topological_order(&self, edges: &[(u64, u64)], node_count: u64, order: &[u64]) -> bool;

    /// Whether every dependency index in `deps` is among `completed`.
    fn deps_satisfied(&self, deps: &[u64], completed: &[u64]) -> bool;

    /// How many dependency indices in `deps` are not among `completed`.
    fn unsatisfied_count(&self, deps: &[u64], completed: &[u64]) -> u64;
}

/// A checked execution order with the canonical node index map and per-node dependencies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionPlan {
    /// Node ids in the oracle's topological order.
    pub order_ids: Vec<String>,
    /// Each node id's index among the sorted node ids.
    pub node_index: alloc::collections::BTreeMap<String, u64>,
    /// Each node id's sorted, distinct dependency indices.
    pub dependency_indices: alloc::collections::BTreeMap<String, Vec<u64>>,
}

/// Plan `nodes` and `edges`: sorted index mapping, oracle order checked by the oracle, and the
/// dependency indices of every node.
pub fn execution_plan<V>(
    nodes: &[StageNode<V>],
    edges: &[StageEdge],
    oracle: &impl DependencyOracle,
) -> Result<ExecutionPlan> {
    let mapping = index_graph(nodes, edges)?;
    if mapping.node_ids.len().checked_add(mapping.edges.len()).is_none() {
        return Err(WorkflowError::rejected("job dag trellis mapping exceeds topo-sort size precondition"));
    }
    let order_ids = ordered_ids(&mapping, oracle)?;
    let dependency_indices = dependency_index_map(&mapping)?;
    Ok(ExecutionPlan {
        order_ids,
        node_index: mapping.node_index,
        dependency_indices,
    })
}

/// The oracle's execution order of a graph.
pub fn execution_order<V>(
    nodes: &[StageNode<V>],
    edges: &[StageEdge],
    oracle: &impl DependencyOracle,
) -> Result<Vec<String>> {
    Ok(execution_plan(nodes, edges, oracle)?.order_ids)
}

/// Refuse a graph that cannot be planned.
pub fn validate_topology<V>(nodes: &[StageNode<V>], edges: &[StageEdge], oracle: &impl DependencyOracle) -> Result<()> {
    execution_plan(nodes, edges, oracle).map(|_| ())
}

/// Whether both oracle readiness checks admit `node_id` after the `completed` indices.
pub fn dependencies_ready(
    plan: &ExecutionPlan,
    node_id: &str,
    completed: &[u64],
    oracle: &impl DependencyOracle,
) -> bool {
    let deps = plan.dependency_indices.get(node_id).map_or(&[][..], Vec::as_slice);
    oracle.deps_satisfied(deps, completed) && oracle.unsatisfied_count(deps, completed) == 0
}
