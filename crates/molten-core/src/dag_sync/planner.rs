use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.dag_sync.traversal_core]
pub fn plan_graph_pull(graph: &PullGraph, request: &GraphPullRequest) -> GraphPlanResult {
    let issues = validate_shape(graph, request);
    if !issues.is_empty() {
        return GraphPlanResult { plan: None, issues };
    }
    match derive_plan_context(graph, request).and_then(|context| finish_plan(request, context)) {
        Ok(plan) => GraphPlanResult {
            plan: Some(plan),
            issues: Vec::new(),
        },
        Err(issue) => failed(issue),
    }
}

struct PlanContext<'a> {
    nodes: alloc::collections::BTreeMap<DagNodeRef, &'a GraphNode>,
    topological_nodes: Vec<DagNodeRef>,
    inventory: alloc::collections::BTreeSet<GraphObjectRef>,
    verified: alloc::collections::BTreeSet<GraphObjectRef>,
    root_refs: Vec<DagRootRef>,
    schema_refs: Vec<DagSchemaRef>,
    peers: alloc::collections::BTreeSet<GraphPeerId>,
    peer_refs: Vec<GraphPeerId>,
}

fn derive_plan_context<'a>(
    graph: &'a PullGraph,
    request: &GraphPullRequest,
) -> Result<PlanContext<'a>, GraphPullError> {
    let nodes = graph
        .nodes
        .iter()
        .map(|node| (node.node_ref.clone(), node))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let roots = graph
        .roots
        .iter()
        .map(|root| (root.root_ref.clone(), root))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let reachable = reachable_nodes(request, &roots, &nodes)?;
    let topological_nodes = topological_order(&reachable, &nodes, &request.bounds)?;
    let inventory = unique_objects(&request.inventory.available)?;
    let mut root_refs = request.root_refs.clone();
    root_refs.sort();
    root_refs.dedup();
    let schema_refs = progress_schema_refs(&root_refs, &roots, &reachable, &nodes)?;
    let peers = request.peers.iter().cloned().collect::<alloc::collections::BTreeSet<_>>();
    let peer_refs = peers.iter().cloned().collect::<Vec<_>>();
    let progress_context = ProgressCheckContext {
        reachable: &reachable,
        nodes: &nodes,
        root_refs: &root_refs,
        schema_refs: &schema_refs,
        peers: &peer_refs,
    };
    let verified = validate_progress(request, &progress_context)?;
    debug_assert_eq!(topological_nodes.len(), reachable.len());
    debug_assert!(root_refs.windows(2).all(|pair| pair[0] < pair[1]));
    Ok(PlanContext {
        nodes,
        topological_nodes,
        inventory,
        verified,
        root_refs,
        schema_refs,
        peers,
        peer_refs,
    })
}

fn finish_plan(request: &GraphPullRequest, context: PlanContext<'_>) -> Result<GraphPullPlan, GraphPullError> {
    let objects = strategy_objects(request.strategy, &context.topological_nodes, &context.nodes);
    let missing = objects
        .into_iter()
        .filter(|object| !context.inventory.contains(object) && !context.verified.contains(object))
        .collect::<Vec<_>>();
    if missing.len() > request.bounds.max_steps {
        return Err(GraphPullError::StepBoundExceeded);
    }
    let requests = missing
        .iter()
        .enumerate()
        .map(|(sequence, object_ref)| GraphFetchRequest {
            object_ref: object_ref.clone(),
            assigned_peer: assigned_peer(request.strategy, object_ref, &context.peers),
            sequence,
        })
        .collect::<Vec<_>>();
    let identity_input = PlanDigestInput {
        request,
        roots: &context.root_refs,
        schemas: &context.schema_refs,
        peers: &context.peer_refs,
        nodes: &context.topological_nodes,
        requests: &requests,
    };
    let plan_ref = identify_plan(&identity_input)?;
    debug_assert!(missing.len() <= request.bounds.max_steps);
    debug_assert_eq!(requests.len(), missing.len());
    Ok(GraphPullPlan {
        plan_ref,
        epoch_ref: request.epoch_ref.clone(),
        generation: request.generation,
        strategy: request.strategy,
        roots: context.root_refs,
        schema_refs: context.schema_refs,
        peers: context.peer_refs,
        topological_nodes: context.topological_nodes,
        complete: missing.is_empty(),
        missing,
        requests,
    })
}

// r[impl molten.dag_sync.receiver_driven]
pub fn admit_graph_response(
    plan: &GraphPullPlan,
    progress: &GraphPullProgress,
    observation: &GraphResponseObservation,
) -> Result<GraphPullProgress, GraphPullError> {
    if observation.epoch_ref != plan.epoch_ref || progress.epoch_ref != plan.epoch_ref {
        return Err(GraphPullError::ResponseEpochMismatch);
    }
    if observation.generation != plan.generation || progress.generation != plan.generation {
        return Err(GraphPullError::ResponseGenerationMismatch);
    }
    let Some(expected) = plan.requests.iter().find(|request| request.object_ref == observation.object_ref) else {
        return Err(GraphPullError::UnsolicitedResponse);
    };
    if expected.assigned_peer != observation.assigned_peer {
        return Err(GraphPullError::ResponsePeerMismatch);
    }
    if progress.verified.contains(&observation.object_ref) {
        return Err(GraphPullError::DuplicateResponse);
    }
    if !observation.identity_verified {
        return Err(GraphPullError::ResponseIdentityMismatch);
    }
    if !observation.authorization_admitted {
        return Err(GraphPullError::ResponseUnauthorized);
    }
    if observation.encoded_bytes == 0 || observation.encoded_bytes > MAX_DAG_BYTES {
        return Err(GraphPullError::ResponseByteMismatch);
    }
    let mut verified = progress.verified.clone();
    verified.push(observation.object_ref.clone());
    verified.sort();
    let steps_completed = progress.steps_completed.checked_add(1).ok_or(GraphPullError::StepBoundExceeded)?;
    if steps_completed > MAX_DAG_STEPS {
        return Err(GraphPullError::StepBoundExceeded);
    }
    debug_assert!(steps_completed <= MAX_DAG_STEPS);
    debug_assert!(verified.contains(&observation.object_ref));
    Ok(GraphPullProgress {
        epoch_ref: progress.epoch_ref.clone(),
        generation: progress.generation,
        strategy: progress.strategy,
        policy_ref: progress.policy_ref.clone(),
        root_refs: progress.root_refs.clone(),
        schema_refs: progress.schema_refs.clone(),
        peers: progress.peers.clone(),
        verified,
        steps_completed,
    })
}

fn failed(issue: GraphPullError) -> GraphPlanResult {
    GraphPlanResult {
        plan: None,
        issues: vec![issue],
    }
}
