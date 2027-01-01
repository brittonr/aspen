use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.dag_sync.traversal_core]
pub(super) fn validate_shape(graph: &PullGraph, request: &GraphPullRequest) -> Vec<GraphPullError> {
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
}

// r[impl molten.dag_sync.traversal_core]
pub(super) fn reachable_nodes(
    request: &GraphPullRequest,
    roots: &alloc::collections::BTreeMap<DagRootRef, &GraphRoot>,
    nodes: &alloc::collections::BTreeMap<DagNodeRef, &GraphNode>,
) -> Result<alloc::collections::BTreeSet<DagNodeRef>, GraphPullError> {
    let mut stack = request
        .root_refs
        .iter()
        .filter_map(|root_ref| roots.get(root_ref).map(|root| root.node_ref.clone()))
        .collect::<Vec<_>>();
    stack.sort_by(|left, right| right.cmp(left));
    let mut visited = alloc::collections::BTreeSet::new();
    let mut steps = 0_usize;
    while let Some(node_ref) = stack.pop() {
        steps = steps.checked_add(1).ok_or(GraphPullError::StepBoundExceeded)?;
        if steps > request.bounds.max_steps {
            return Err(GraphPullError::StepBoundExceeded);
        }
        if !visited.insert(node_ref.clone()) {
            continue;
        }
        let node = nodes.get(&node_ref).ok_or(GraphPullError::UnknownRoot)?;
        let mut targets = node.edges.iter().map(|edge| edge.target.clone()).collect::<Vec<_>>();
        targets.sort_by(|left, right| right.cmp(left));
        stack.extend(targets);
    }
    if visited.len() > request.bounds.max_nodes {
        return Err(GraphPullError::TooManyNodes);
    }
    Ok(visited)
}

// r[impl molten.dag_sync.traversal_core]
pub(super) fn topological_order(
    reachable: &alloc::collections::BTreeSet<DagNodeRef>,
    nodes: &alloc::collections::BTreeMap<DagNodeRef, &GraphNode>,
    bounds: &GraphBounds,
) -> Result<Vec<DagNodeRef>, GraphPullError> {
    let mut indegree = reachable
        .iter()
        .map(|node_ref| (node_ref.clone(), 0_usize))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let mut bytes = 0_u64;
    for node_ref in reachable {
        let node = nodes.get(node_ref).ok_or(GraphPullError::UnknownEdgeTarget)?;
        bytes = bytes.checked_add(node.encoded_bytes).ok_or(GraphPullError::ByteBoundExceeded)?;
        for edge in &node.edges {
            if reachable.contains(&edge.target) {
                let value = indegree.get_mut(&edge.target).ok_or(GraphPullError::UnknownEdgeTarget)?;
                *value = value.checked_add(1).ok_or(GraphPullError::TooManyEdges)?;
            }
        }
    }
    if bytes > bounds.max_bytes {
        return Err(GraphPullError::ByteBoundExceeded);
    }
    let mut ready = indegree
        .iter()
        .filter_map(|(node_ref, degree)| (*degree == 0).then_some(node_ref.clone()))
        .collect::<alloc::collections::BTreeSet<_>>();
    let mut order = Vec::with_capacity(reachable.len());
    let mut depth = reachable
        .iter()
        .map(|node_ref| (node_ref.clone(), 0_usize))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    while let Some(node_ref) = ready.pop_first() {
        order.push(node_ref.clone());
        let node_depth = *depth.get(&node_ref).ok_or(GraphPullError::DepthBoundExceeded)?;
        if node_depth > bounds.max_depth {
            return Err(GraphPullError::DepthBoundExceeded);
        }
        let node = nodes.get(&node_ref).ok_or(GraphPullError::UnknownEdgeTarget)?;
        let mut edges = node.edges.iter().collect::<Vec<_>>();
        edges.sort();
        for edge in edges {
            if !reachable.contains(&edge.target) {
                continue;
            }
            let target_depth = depth.get_mut(&edge.target).ok_or(GraphPullError::DepthBoundExceeded)?;
            *target_depth = (*target_depth).max(node_depth.saturating_add(1));
            let degree = indegree.get_mut(&edge.target).ok_or(GraphPullError::UnknownEdgeTarget)?;
            *degree = degree.checked_sub(1).ok_or(GraphPullError::Cycle)?;
            if *degree == 0 {
                ready.insert(edge.target.clone());
            }
        }
    }
    if order.len() != reachable.len() {
        return Err(GraphPullError::Cycle);
    }
    Ok(order)
}

pub(super) struct ProgressCheckContext<'a> {
    pub reachable: &'a alloc::collections::BTreeSet<DagNodeRef>,
    pub nodes: &'a alloc::collections::BTreeMap<DagNodeRef, &'a GraphNode>,
    pub root_refs: &'a [DagRootRef],
    pub schema_refs: &'a [DagSchemaRef],
    pub peers: &'a [GraphPeerId],
}

// r[impl molten.dag_sync.resume_fencing]
pub(super) fn validate_progress(
    request: &GraphPullRequest,
    context: &ProgressCheckContext<'_>,
) -> Result<alloc::collections::BTreeSet<GraphObjectRef>, GraphPullError> {
    let Some(progress) = &request.progress else {
        return Ok(alloc::collections::BTreeSet::new());
    };
    if progress.epoch_ref != request.epoch_ref {
        return Err(GraphPullError::ProgressEpochMismatch);
    }
    if progress.generation != request.generation {
        return Err(GraphPullError::ProgressGenerationMismatch);
    }
    if progress.strategy != request.strategy {
        return Err(GraphPullError::ProgressStrategyMismatch);
    }
    if progress.policy_ref != request.policy_ref {
        return Err(GraphPullError::ProgressPolicyMismatch);
    }
    if progress.root_refs != context.root_refs {
        return Err(GraphPullError::ProgressRootMismatch);
    }
    if progress.schema_refs != context.schema_refs {
        return Err(GraphPullError::ProgressSchemaMismatch);
    }
    if progress.peers != context.peers {
        return Err(GraphPullError::ProgressPeerAssignmentMismatch);
    }
    if progress.steps_completed > request.bounds.max_steps {
        return Err(GraphPullError::ProgressStepRegression);
    }
    let verified = unique_objects(&progress.verified)?;
    let valid_objects =
        strategy_objects(request.strategy, &context.reachable.iter().cloned().collect::<Vec<_>>(), context.nodes)
            .into_iter()
            .collect::<alloc::collections::BTreeSet<_>>();
    if verified.iter().any(|object| !valid_objects.contains(object)) {
        return Err(GraphPullError::ProgressContainsUnknownObject);
    }
    Ok(verified)
}

// r[impl molten.dag_sync.strategy_profiles]
pub(super) fn strategy_objects(
    strategy: GraphPullStrategy,
    order: &[DagNodeRef],
    nodes: &alloc::collections::BTreeMap<DagNodeRef, &GraphNode>,
) -> Vec<GraphObjectRef> {
    let mut objects = Vec::new();
    match strategy {
        GraphPullStrategy::StemFirst => {
            objects.extend(order.iter().cloned().map(GraphObjectRef::Node));
            objects.extend(order.iter().filter_map(|node_ref| {
                nodes.get(node_ref).and_then(|node| node.payload_ref.clone()).map(GraphObjectRef::Content)
            }));
        }
        GraphPullStrategy::LeafOnly => {
            objects.extend(order.iter().filter_map(|node_ref| {
                let node = nodes.get(node_ref)?;
                node.edges.is_empty().then(|| node.payload_ref.clone().map(GraphObjectRef::Content)).flatten()
            }));
        }
        GraphPullStrategy::Full | GraphPullStrategy::Resumable | GraphPullStrategy::PeerPartitioned => {
            for node_ref in order {
                objects.push(GraphObjectRef::Node(node_ref.clone()));
                if let Some(content_ref) = nodes.get(node_ref).and_then(|node| node.payload_ref.clone()) {
                    objects.push(GraphObjectRef::Content(content_ref));
                }
            }
        }
    }
    let mut seen = alloc::collections::BTreeSet::new();
    objects.retain(|object| seen.insert(object.clone()));
    objects
}

pub(super) fn unique_objects(
    objects: &[GraphObjectRef],
) -> Result<alloc::collections::BTreeSet<GraphObjectRef>, GraphPullError> {
    let mut unique = alloc::collections::BTreeSet::new();
    for object in objects {
        if !unique.insert(object.clone()) {
            return Err(GraphPullError::DuplicateInventoryObject);
        }
    }
    Ok(unique)
}
