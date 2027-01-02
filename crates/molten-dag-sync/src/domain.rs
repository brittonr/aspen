use molten_core::dag_sync::*;

const JOB_NODE_CONTEXT: &str = "onixresearch.molten.dag-sync.job-node.v1";
const JOB_ROOT_CONTEXT: &str = "onixresearch.molten.dag-sync.job-root.v1";
const JOB_SCHEMA_CONTEXT: &str = "onixresearch.molten.dag-sync.job-schema-set.v1";
const ARTIFACT_SCHEMA_CONTEXT: &str = "onixresearch.molten.dag-sync.artifact-schema.v1";

// r[impl molten.dag_sync.domain_boundary]
pub fn project_workflow_graph(
    dag: &molten_job_dag_core::graph::WorkflowTopology<preserves::IOValue>,
) -> molten_node_host::error::Result<PullGraph> {
    let schema_ref = derived_schema(JOB_SCHEMA_CONTEXT, &dag.schema_refs)?;
    let node_refs = dag
        .nodes
        .iter()
        .map(|node| Ok((node.id.clone(), derived_node(JOB_NODE_CONTEXT, &[dag.job_ref.as_str(), node.id.as_str()])?)))
        .collect::<molten_node_host::error::Result<std::collections::BTreeMap<_, _>>>()?;
    let mut reverse_edges = std::collections::BTreeMap::<String, Vec<GraphEdge>>::new();
    for edge in &dag.edges {
        let source = node_refs
            .get(&edge.from_node)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("job DAG edge source is unknown"))?;
        if !node_refs.contains_key(&edge.to_node) {
            return Err(molten_node_host::error::Failure::invalid_harness("job DAG edge destination is unknown"));
        }
        reverse_edges.entry(edge.to_node.clone()).or_default().push(GraphEdge {
            kind: GraphEdgeKind::Dependency,
            target: source.clone(),
        });
    }
    let nodes = dag
        .nodes
        .iter()
        .map(|node| {
            let bytes = molten_preserves_shell::canonical_bytes(&node.config)?;
            let encoded_bytes = u64::try_from(bytes.len())
                .map_err(|_| molten_node_host::error::Failure::invalid_harness("job node bytes exceed u64"))?;
            let payload_ref = node
                .stage_artifact_ref
                .as_ref()
                .map(|reference| DagContentRef::new(reference.clone()))
                .transpose()
                .map_err(graph_reference_error)?;
            let mut edges = reverse_edges.remove(&node.id).unwrap_or_default();
            edges.sort();
            Ok(GraphNode {
                node_ref: node_refs
                    .get(&node.id)
                    .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("job node identity is missing"))?
                    .clone(),
                schema_ref: schema_ref.clone(),
                payload_ref,
                encoded_bytes,
                edges,
            })
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    let roots = dag
        .output_roots
        .iter()
        .map(|output| {
            let node_ref = node_refs
                .get(output)
                .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("job output root is unknown"))?;
            Ok(GraphRoot {
                root_ref: derived_root(JOB_ROOT_CONTEXT, &[dag.job_ref.as_str(), output.as_str()])?,
                domain: "molten-job-dag".to_string(),
                node_ref: node_ref.clone(),
                schema_ref: schema_ref.clone(),
            })
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    debug_assert_eq!(nodes.len(), dag.nodes.len());
    debug_assert_eq!(roots.len(), dag.output_roots.len());
    Ok(PullGraph { roots, nodes })
}

// r[impl molten.dag_sync.domain_boundary]
pub fn project_artifact_closure(
    closure: &molten_artifacts::ArtifactClosure,
    edges: &[molten_artifacts::ArtifactDependencyEdge],
) -> molten_node_host::error::Result<PullGraph> {
    if !closure.missing_refs.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "incomplete artifact closure cannot become a completed DAG projection",
        ));
    }
    let members = closure.closure_refs.iter().cloned().collect::<std::collections::BTreeSet<_>>();
    let schema_ref = derived_schema(ARTIFACT_SCHEMA_CONTEXT, &["artifact-dependency-v1".to_string()])?;
    let mut by_source = std::collections::BTreeMap::<String, Vec<GraphEdge>>::new();
    for edge in edges {
        if !members.contains(&edge.source_ref) || !members.contains(&edge.target_ref) {
            continue;
        }
        by_source.entry(edge.source_ref.clone()).or_default().push(GraphEdge {
            kind: GraphEdgeKind::Dependency,
            target: DagNodeRef::new(edge.target_ref.clone()).map_err(graph_reference_error)?,
        });
    }
    let nodes = members
        .iter()
        .map(|reference| {
            let mut node_edges = by_source.remove(reference).unwrap_or_default();
            node_edges.sort();
            Ok(GraphNode {
                node_ref: DagNodeRef::new(reference.clone()).map_err(graph_reference_error)?,
                schema_ref: schema_ref.clone(),
                payload_ref: Some(DagContentRef::new(reference.clone()).map_err(graph_reference_error)?),
                encoded_bytes: u64::try_from(reference.len()).map_err(|_| {
                    molten_node_host::error::Failure::invalid_harness("artifact reference length exceeds u64")
                })?,
                edges: node_edges,
            })
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    let roots = closure
        .roots
        .iter()
        .map(|reference| {
            if !members.contains(reference) {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "artifact closure root is not a closure member",
                ));
            }
            Ok(GraphRoot {
                root_ref: DagRootRef::new(reference.clone()).map_err(graph_reference_error)?,
                domain: "molten-artifact-closure".to_string(),
                node_ref: DagNodeRef::new(reference.clone()).map_err(graph_reference_error)?,
                schema_ref: schema_ref.clone(),
            })
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    debug_assert_eq!(nodes.len(), members.len());
    debug_assert_eq!(roots.len(), closure.roots.len());
    Ok(PullGraph { roots, nodes })
}

fn derived_node(context: &'static str, fields: &[&str]) -> molten_node_host::error::Result<DagNodeRef> {
    DagNodeRef::new(derived(context, fields)?).map_err(graph_reference_error)
}

fn derived_root(context: &'static str, fields: &[&str]) -> molten_node_host::error::Result<DagRootRef> {
    DagRootRef::new(derived(context, fields)?).map_err(graph_reference_error)
}

fn derived_schema(context: &'static str, fields: &[String]) -> molten_node_host::error::Result<DagSchemaRef> {
    let values = fields.iter().map(String::as_str).collect::<Vec<_>>();
    DagSchemaRef::new(derived(context, &values)?).map_err(graph_reference_error)
}

fn derived(context: &'static str, fields: &[&str]) -> molten_node_host::error::Result<String> {
    let mut hasher = blake3::Hasher::new_derive_key(context);
    for field in fields {
        let len_bytes = u64::try_from(field.len())
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("DAG domain field length exceeds u64"))?;
        hasher.update(&len_bytes.to_be_bytes());
        hasher.update(field.as_bytes());
    }
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

fn graph_reference_error(error: GraphPointerError) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("DAG domain projection reference is invalid: {error:?}"))
}
