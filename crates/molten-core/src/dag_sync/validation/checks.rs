use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.dag_sync.traversal_core]
pub(in super::super) fn validate_shape(graph: &PullGraph, request: &GraphPullRequest) -> Vec<GraphPullError> {
    let mut issues = alloc::collections::BTreeSet::new();
    validate_request_shape(graph, request, &mut issues);
    validate_root_shape(graph, request, &mut issues);
    validate_node_shape(graph, request, &mut issues);
    issues.into_iter().collect()
}

fn validate_request_shape(
    graph: &PullGraph,
    request: &GraphPullRequest,
    issues: &mut alloc::collections::BTreeSet<GraphPullError>,
) {
    let bounds = request.bounds;
    let count_bounds = [
        bounds.max_nodes,
        bounds.max_edges,
        bounds.max_roots,
        bounds.max_depth,
        bounds.max_steps,
        bounds.max_peers,
    ];
    if bounds.max_bytes == 0 || count_bounds.contains(&0) {
        issues.insert(GraphPullError::InvalidBounds);
    }
    if request.generation == 0 {
        issues.insert(GraphPullError::ProgressGenerationMismatch);
    }
    if request.root_refs.is_empty() {
        issues.insert(GraphPullError::EmptyRoots);
    }
    if graph.roots.len() > bounds.max_roots || request.root_refs.len() > bounds.max_roots {
        issues.insert(GraphPullError::TooManyRoots);
    }
    if graph.nodes.len() > bounds.max_nodes {
        issues.insert(GraphPullError::TooManyNodes);
    }
    if request.peers.len() > bounds.max_peers {
        issues.insert(GraphPullError::TooManyPeers);
    }
    if request.strategy == GraphPullStrategy::PeerPartitioned && request.peers.is_empty() {
        issues.insert(GraphPullError::StrategyRequiresPeers);
    }
    debug_assert!(issues.contains(&GraphPullError::EmptyRoots) || !request.root_refs.is_empty());
    debug_assert!(issues.contains(&GraphPullError::TooManyNodes) || graph.nodes.len() <= bounds.max_nodes);
}

fn validate_root_shape(
    graph: &PullGraph,
    request: &GraphPullRequest,
    issues: &mut alloc::collections::BTreeSet<GraphPullError>,
) {
    let mut root_refs = alloc::collections::BTreeSet::new();
    for root in &graph.roots {
        if !root_refs.insert(root.root_ref.clone()) {
            issues.insert(GraphPullError::DuplicateRoot);
        }
        if root.validate_domain().is_err() {
            issues.insert(GraphPullError::InvalidDomain);
        }
    }
    let mut requested_roots = alloc::collections::BTreeSet::new();
    for root in &request.root_refs {
        if !requested_roots.insert(root.clone()) {
            issues.insert(GraphPullError::DuplicateRoot);
        }
        if !root_refs.contains(root) {
            issues.insert(GraphPullError::UnknownRoot);
        }
    }
    debug_assert!(issues.contains(&GraphPullError::DuplicateRoot) || root_refs.len() == graph.roots.len());
    debug_assert!(issues.contains(&GraphPullError::DuplicateRoot) || requested_roots.len() == request.root_refs.len());
}

fn validate_node_shape(
    graph: &PullGraph,
    request: &GraphPullRequest,
    issues: &mut alloc::collections::BTreeSet<GraphPullError>,
) {
    let mut node_refs = alloc::collections::BTreeSet::new();
    let mut edge_count = 0_usize;
    for node in &graph.nodes {
        if !node_refs.insert(node.node_ref.clone()) {
            issues.insert(GraphPullError::DuplicateNode);
        }
        if node.encoded_bytes == 0 || node.encoded_bytes > request.bounds.max_bytes {
            issues.insert(GraphPullError::InvalidNodeLength);
        }
        edge_count = edge_count.saturating_add(node.edges.len());
        let mut edges = alloc::collections::BTreeSet::new();
        if node.edges.iter().any(|edge| !edges.insert(edge.clone())) {
            issues.insert(GraphPullError::DuplicateEdge);
        }
    }
    if edge_count > request.bounds.max_edges {
        issues.insert(GraphPullError::TooManyEdges);
    }
    if graph.nodes.iter().any(|node| node.edges.iter().any(|edge| !node_refs.contains(&edge.target))) {
        issues.insert(GraphPullError::UnknownEdgeTarget);
    }
    debug_assert!(issues.contains(&GraphPullError::DuplicateNode) || node_refs.len() == graph.nodes.len());
    debug_assert!(issues.contains(&GraphPullError::TooManyEdges) || edge_count <= request.bounds.max_edges);
}
