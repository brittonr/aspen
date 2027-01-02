#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod support;

use self::support::*;
use super::*;

// r[impl molten.world_distribution.closure]
pub fn project_replica_dag(input: &ReplicaDagProjectionInput) -> Result<ReplicaDagProjection, Vec<ReplicaMeshIssue>> {
    let (commits, roots) = index_and_validate_dag_inputs(input)?;
    let commit_schema = commit_schema_ref().map_err(|issue| vec![issue])?;
    let mut commit_parts = project_commit_nodes(&commits, &commit_schema)?;
    let root_parts = project_root_nodes(&roots)?;
    let total_bytes = add_bytes(ByteAdd {
        current: commit_parts.total_bytes,
        additional: root_parts.total_bytes,
    })?;
    commit_parts.nodes.extend(root_parts.nodes);
    commit_parts.objects.extend(root_parts.objects);
    commit_parts.nodes.sort_by(|left, right| left.node_ref.cmp(&right.node_ref));
    commit_parts.objects.sort_by(|left, right| left.object_ref.cmp(&right.object_ref));
    let graph = crate::dag_sync::PullGraph {
        roots: vec![crate::dag_sync::GraphRoot {
            root_ref: root_ref(input.requested.as_str())?,
            domain: WORLD_DAG_DOMAIN.to_string(),
            node_ref: node_ref(input.requested.as_str())?,
            schema_ref: commit_schema,
        }],
        nodes: commit_parts.nodes,
    };
    debug_assert_eq!(graph.nodes.len(), commit_parts.objects.len());
    debug_assert_eq!(graph.roots.len(), 1);
    Ok(ReplicaDagProjection {
        requested: input.requested.clone(),
        graph,
        objects: commit_parts.objects,
        total_bytes,
    })
}

struct ProjectedDagParts {
    nodes: Vec<crate::dag_sync::GraphNode>,
    objects: Vec<ReplicaObjectDescriptor>,
    total_bytes: u64,
}

type ValidatedDagInputs<'a> = (
    alloc::collections::BTreeMap<crate::world_commit::WorldCommitRef, &'a ReplicaCommitObject>,
    alloc::collections::BTreeMap<crate::world_commit::RevisionRootRef, &'a ReplicaRootObject>,
);

fn index_and_validate_dag_inputs(
    input: &ReplicaDagProjectionInput,
) -> Result<ValidatedDagInputs<'_>, Vec<ReplicaMeshIssue>> {
    let max_issues = input.commits.len().saturating_add(input.roots.len()).saturating_add(1);
    let mut issues = Vec::with_capacity(max_issues);
    validate_projection_bounds(input, &mut issues);
    let mut commits = alloc::collections::BTreeMap::new();
    let mut roots = alloc::collections::BTreeMap::new();

    for commit in &input.commits {
        if commits.insert(commit.commit_ref.clone(), commit).is_some() {
            issues.push(duplicate_commit_issue(&commit.commit_ref));
        }
        validate_commit(commit, &input.bounds, &mut issues);
    }
    for root in &input.roots {
        if roots.insert(root.root.clone(), root).is_some() {
            issues.push(duplicate_root_issue(&root.root));
        }
        if root.encoded_bytes == 0 {
            issues.push(empty_root_issue(&root.root));
        }
    }
    if !commits.contains_key(&input.requested) {
        issues.push(ReplicaMeshIssue::MissingRequestedCommit);
    }
    validate_dependencies(&commits, &roots, &mut issues);
    if !issues.is_empty() {
        return Err(normalize_issues(issues));
    }
    debug_assert_eq!(commits.len(), input.commits.len());
    debug_assert!(commits.contains_key(&input.requested));
    Ok((commits, roots))
}

fn project_commit_nodes(
    commits: &alloc::collections::BTreeMap<crate::world_commit::WorldCommitRef, &ReplicaCommitObject>,
    commit_schema: &crate::dag_sync::DagSchemaRef,
) -> Result<ProjectedDagParts, Vec<ReplicaMeshIssue>> {
    let mut nodes = Vec::with_capacity(commits.len());
    let mut objects = Vec::with_capacity(commits.len());
    let mut total_bytes = 0_u64;
    for commit in commits.values() {
        let (node, object, encoded_bytes) = project_commit_node(commit, commit_schema)?;
        total_bytes = add_bytes(ByteAdd {
            current: total_bytes,
            additional: encoded_bytes,
        })?;
        nodes.push(node);
        objects.push(object);
    }
    Ok(ProjectedDagParts {
        nodes,
        objects,
        total_bytes,
    })
}

fn project_commit_node(
    commit: &ReplicaCommitObject,
    commit_schema: &crate::dag_sync::DagSchemaRef,
) -> Result<(crate::dag_sync::GraphNode, ReplicaObjectDescriptor, u64), Vec<ReplicaMeshIssue>> {
    let encoded_bytes =
        u64::try_from(commit.canonical_bytes.len()).map_err(|_| vec![ReplicaMeshIssue::ByteLimitExceeded])?;
    let mut edges = Vec::with_capacity(commit.core.parents.len().saturating_add(commit.core.roots.len()));
    for parent in &commit.core.parents {
        edges.push(crate::dag_sync::GraphEdge {
            kind: crate::dag_sync::GraphEdgeKind::Child,
            target: node_ref(parent.as_str())?,
        });
    }
    for root in &commit.core.roots {
        edges.push(crate::dag_sync::GraphEdge {
            kind: crate::dag_sync::GraphEdgeKind::Dependency,
            target: node_ref(root.as_str())?,
        });
    }
    edges.sort();
    let node = crate::dag_sync::GraphNode {
        node_ref: node_ref(commit.commit_ref.as_str())?,
        schema_ref: commit_schema.clone(),
        payload_ref: None,
        encoded_bytes,
        edges,
    };
    let object = ReplicaObjectDescriptor {
        object_ref: ReplicaObjectRef::Commit(commit.commit_ref.clone()),
        domain: ReplicaObjectDomain::Commit,
        schema_ref: commit_schema.clone(),
        encoded_bytes,
    };
    debug_assert_eq!(node.encoded_bytes, object.encoded_bytes);
    debug_assert_eq!(node.edges.len(), commit.core.parents.len().saturating_add(commit.core.roots.len()));
    Ok((node, object, encoded_bytes))
}

fn project_root_nodes(
    roots: &alloc::collections::BTreeMap<crate::world_commit::RevisionRootRef, &ReplicaRootObject>,
) -> Result<ProjectedDagParts, Vec<ReplicaMeshIssue>> {
    let mut nodes = Vec::with_capacity(roots.len());
    let mut objects = Vec::with_capacity(roots.len());
    let mut total_bytes = 0_u64;
    for root in roots.values() {
        total_bytes = add_bytes(ByteAdd {
            current: total_bytes,
            additional: root.encoded_bytes,
        })?;
        nodes.push(crate::dag_sync::GraphNode {
            node_ref: node_ref(root.root.as_str())?,
            schema_ref: root.schema_ref.clone(),
            payload_ref: None,
            encoded_bytes: root.encoded_bytes,
            edges: Vec::new(),
        });
        objects.push(ReplicaObjectDescriptor {
            object_ref: ReplicaObjectRef::Root(root.root.clone()),
            domain: ReplicaObjectDomain::Root(root.root.kind()),
            schema_ref: root.schema_ref.clone(),
            encoded_bytes: root.encoded_bytes,
        });
    }
    debug_assert_eq!(nodes.len(), roots.len());
    debug_assert_eq!(objects.len(), roots.len());
    Ok(ProjectedDagParts {
        nodes,
        objects,
        total_bytes,
    })
}

fn validate_bundle_context(
    projection: &ReplicaDagProjection,
    context: &ReplicaSyncContext,
) -> Result<(), Vec<ReplicaMeshIssue>> {
    let known = projection
        .objects
        .iter()
        .map(|descriptor| descriptor.object_ref.clone())
        .collect::<alloc::collections::BTreeSet<_>>();
    let mut issues = context
        .inventory
        .iter()
        .filter(|object| !known.contains(*object))
        .map(|object| ReplicaMeshIssue::InventoryObjectUnknown(object.as_str().to_string()))
        .collect::<Vec<_>>();
    if context.bounds.max_nodes > MAX_WORLD_DISTRIBUTION_OBJECTS
        || context.bounds.max_steps > MAX_WORLD_DISTRIBUTION_OBJECTS
        || context.bounds.max_bytes > MAX_WORLD_DISTRIBUTION_BYTES
    {
        issues.push(ReplicaMeshIssue::InvalidBounds("world-sync-context"));
    }
    if !issues.is_empty() {
        return Err(normalize_issues(issues));
    }
    debug_assert!(context.bounds.max_nodes <= MAX_WORLD_DISTRIBUTION_OBJECTS);
    debug_assert!(context.bounds.max_bytes <= MAX_WORLD_DISTRIBUTION_BYTES);
    Ok(())
}

// r[impl molten.world_distribution.closure]
// r[impl molten.world_distribution.partial]
pub fn plan_replica_bundle(
    projection: &ReplicaDagProjection,
    context: &ReplicaSyncContext,
) -> Result<ReplicaBundlePlan, Vec<ReplicaMeshIssue>> {
    validate_bundle_context(projection, context)?;
    let available = context
        .inventory
        .iter()
        .map(replica_object_to_dag)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|issue| vec![issue])?;
    let request = crate::dag_sync::GraphPullRequest {
        root_refs: vec![root_ref(projection.requested.as_str())?],
        strategy: context.strategy,
        inventory: crate::dag_sync::GraphInventory { available },
        progress: context.progress.clone(),
        peers: context.peers.clone(),
        epoch_ref: context.epoch_ref.clone(),
        generation: context.generation,
        policy_ref: context.policy_ref.clone(),
        bounds: context.bounds,
    };
    let result = crate::dag_sync::plan_graph_pull(&projection.graph, &request);
    let shared_plan = result.plan.ok_or_else(|| {
        normalize_issues(
            result
                .issues
                .into_iter()
                .map(|issue| ReplicaMeshIssue::DagPlanningDenied(format!("{issue:?}")))
                .collect(),
        )
    })?;
    let missing = shared_plan
        .missing
        .iter()
        .map(|object| {
            dag_object_to_replica(object, &projection.objects).ok_or_else(|| {
                ReplicaMeshIssue::DagPlanningDenied("missing object has no world descriptor".to_string())
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|issue| vec![issue])?;
    debug_assert_eq!(missing.len(), shared_plan.missing.len());
    debug_assert_eq!(request.root_refs.len(), 1);
    Ok(ReplicaBundlePlan {
        projection: projection.clone(),
        request,
        complete: shared_plan.complete,
        shared_plan,
        missing,
        activation_authorized: false,
        non_claims: mesh_non_claims(),
    })
}

// r[impl molten.world_distribution.closure]
pub fn admit_replica_activation(facts: &ReplicaActivationFacts) -> ReplicaActivationDecision {
    let diagnostics = [
        ("closure-incomplete", facts.closure_complete),
        ("object-domain-unverified", facts.domains_verified),
        ("schema-not-admitted", facts.schemas_admitted),
        ("current-policy-denied", facts.current_policy_admitted),
        ("current-authority-denied", facts.current_authority_admitted),
        ("head-claim-not-admitted", facts.claim_admitted),
    ]
    .into_iter()
    .filter(|(_diagnostic, admitted)| !admitted)
    .map(|(diagnostic, _admitted)| diagnostic.to_string())
    .collect::<Vec<_>>();
    ReplicaActivationDecision {
        admitted: diagnostics.is_empty(),
        diagnostics,
        non_claims: mesh_non_claims(),
    }
}
