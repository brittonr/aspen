//! Parsers for canonical job nodes, edges, and graphs.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const NODE_ARITY: u64 = 11;
const EDGE_ARITY: u64 = 7;
const DAG_ARITY: u64 = 10;

/// Parse and admit a `job-dag-v1` or selected-sequence `job-dag-v2` graph: node ids are unique,
/// edges and output roots name nodes, the topology is acyclic under `oracle`, and a
/// selected-sequence graph is admitted by `sequences` and declares no effects.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn parse_workflow_value(
    value: &PackedValue,
    oracle: &impl crate::ordering::DependencyOracle,
    sequences: &impl SequenceAdmission,
    order: &impl AmbientTokenOrder,
) -> Result<WorkflowTopology> {
    let (fields, is_selected) = workflow_fields(value)?;
    let schema = if is_selected {
        SEQUENCE_SCHEMA
    } else {
        molten_preserves_core::schema::JOB_DAG_SCHEMA
    };
    require_schema(&fields[0], schema, molten_preserves_core::view::FieldLabel("job dag"))?;
    let version = record_string(&fields[1], "version")?;
    if version != if is_selected { SEQUENCE_VERSION } else { "v1" } {
        return Err(WorkflowError::rejected(format!("unsupported job dag version {version}")));
    }
    let nodes = parse_node_sequence(&fields[2], order)?;
    let node_ids = unique_node_ids(&nodes)?;
    let edges = parse_edge_sequence(&fields[3])?;
    ensure_edges_name_nodes(&edges, &node_ids)?;
    let output_roots = record_node_id_sequence(&fields[4], "outputs")?;
    ensure_roots_name_nodes(&output_roots, &node_ids)?;
    let checks = parse_checks(&fields[9])?;
    require_check(&checks, "canonical-dag", molten_preserves_core::view::FieldLabel("job dag"))?;
    require_check(&checks, "no-name-identity", molten_preserves_core::view::FieldLabel("job dag"))?;
    crate::ordering::validate_topology(&nodes, &edges, oracle)?;
    if is_selected {
        admit_sequence(sequences, &SequenceFields {
            nodes: &nodes,
            edges: &edges,
            output_roots: &output_roots,
            fields,
        })?;
    }
    debug_assert_eq!(node_ids.len(), nodes.len());
    debug_assert!(!nodes.is_empty());
    Ok(WorkflowTopology {
        job_ref: canonical_hash(value),
        version,
        nodes,
        edges,
        output_roots,
        schema_refs: record_ref_sequence(&fields[5], "schemas")?,
        effect_manifest_refs: record_ref_sequence(&fields[6], "effect-manifests")?,
        policy_refs: record_ref_sequence(&fields[7], "policies")?,
        evidence_refs: record_ref_sequence(&fields[8], "evidence")?,
        value: value.clone(),
    })
}

fn workflow_fields(value: &PackedValue) -> Result<(&[PackedValue], bool)> {
    if let Some(fields) = value.symbol_record_fields(SEQUENCE_LABEL, DAG_ARITY) {
        return Ok((fields, true));
    }
    value
        .symbol_record_fields("job-dag-v1", DAG_ARITY)
        .map(|fields| (fields, false))
        .ok_or_else(|| WorkflowError::rejected("expected versioned job dag"))
}

fn unique_node_ids(nodes: &[StageNode]) -> Result<alloc::collections::BTreeSet<String>> {
    if nodes.is_empty() {
        return Err(WorkflowError::rejected("job dag requires at least one node"));
    }
    let mut node_ids = alloc::collections::BTreeSet::new();
    for node in nodes {
        if !node_ids.insert(node.id.clone()) {
            return Err(WorkflowError::rejected(format!("duplicate job node id {}", node.id)));
        }
    }
    Ok(node_ids)
}

fn ensure_edges_name_nodes(edges: &[StageEdge], node_ids: &alloc::collections::BTreeSet<String>) -> Result<()> {
    for edge in edges {
        if !node_ids.contains(&edge.from_node) {
            return Err(WorkflowError::rejected(format!("job edge from unknown node {}", edge.from_node)));
        }
        if !node_ids.contains(&edge.to_node) {
            return Err(WorkflowError::rejected(format!("job edge to unknown node {}", edge.to_node)));
        }
    }
    Ok(())
}

fn ensure_roots_name_nodes(roots: &[String], node_ids: &alloc::collections::BTreeSet<String>) -> Result<()> {
    match roots.iter().find(|root| !node_ids.contains(*root)) {
        Some(root) => Err(WorkflowError::rejected(format!("job output root {root} is not a node"))),
        None => Ok(()),
    }
}

struct SequenceFields<'a> {
    nodes: &'a [StageNode],
    edges: &'a [StageEdge],
    output_roots: &'a [String],
    fields: &'a [PackedValue],
}

/// Registry admission, then the pure-only rule: a selected-sequence graph declares no effects.
fn admit_sequence(sequences: &impl SequenceAdmission, graph: &SequenceFields<'_>) -> Result<()> {
    sequences.admit(SequenceAdmissionInput {
        nodes: graph.nodes,
        edges: graph.edges,
        output_roots: graph.output_roots,
        nodes_field: &graph.fields[2],
    })?;
    let has_graph_effects = !record_ref_sequence(&graph.fields[6], "effect-manifests")?.is_empty();
    if has_graph_effects || graph.nodes.iter().any(|node| !node.effect_manifest_refs.is_empty()) {
        return Err(WorkflowError::rejected(
            "selected sequence profile is pure-only; effects require runtime admission",
        ));
    }
    Ok(())
}

fn parse_node_sequence(value: &PackedValue, order: &impl AmbientTokenOrder) -> Result<Vec<StageNode>> {
    let items = required_sequence(record_field(value, "nodes")?, "job nodes")?;
    ensure_count_at_most(items.len(), MAX_JOB_NODES, "job nodes")?;
    let mut nodes = Vec::with_capacity(items.len());
    for item in items {
        push_bounded(&mut nodes, parse_stage_node_value(item, order)?, MAX_JOB_NODES, "job nodes")?;
    }
    Ok(nodes)
}

pub fn parse_stage_node_value(value: &PackedValue, order: &impl AmbientTokenOrder) -> Result<StageNode> {
    let fields = top_record(value, "job-node-v1", NODE_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_DAG_NODE_SCHEMA,
        molten_preserves_core::view::FieldLabel("job node"),
    )?;
    let id = record_string(&fields[1], "id")?;
    validate_node_id(&id)?;
    let kind = record_string(&fields[2], "kind")?;
    validate_stage_kind(&kind)?;
    let stage_artifact_ref = record_optional_ref(&fields[3], "stage-artifact")?;
    let input_ports = record_port_sequence(&fields[4], "inputs")?;
    let output_ports = record_port_sequence(&fields[5], "outputs")?;
    let config = record_inner(&fields[6], "config")?;
    reject_mobile_closure_config(&config, order)?;
    let checks = parse_checks(&fields[10])?;
    require_check(&checks, "stage-artifact-not-closure", molten_preserves_core::view::FieldLabel("job node"))?;
    debug_assert!(!id.is_empty());
    debug_assert!(!kind.is_empty());
    Ok(StageNode {
        id,
        kind,
        stage_artifact_ref,
        input_ports,
        output_ports,
        config,
        effect_manifest_refs: record_ref_sequence(&fields[7], "effects")?,
        policy_refs: record_ref_sequence(&fields[8], "policy")?,
        evidence_refs: record_ref_sequence(&fields[9], "evidence")?,
        checks,
    })
}

fn parse_edge_sequence(value: &PackedValue) -> Result<Vec<StageEdge>> {
    let items = required_sequence(record_field(value, "edges")?, "job edges")?;
    ensure_count_at_most(items.len(), MAX_JOB_EDGES, "job edges")?;
    let mut edges = Vec::with_capacity(items.len());
    for item in items {
        push_bounded(&mut edges, parse_stage_edge_value(item)?, MAX_JOB_EDGES, "job edges")?;
    }
    Ok(edges)
}

pub fn parse_stage_edge_value(value: &PackedValue) -> Result<StageEdge> {
    let fields = top_record(value, "job-edge-v1", EDGE_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_DAG_EDGE_SCHEMA,
        molten_preserves_core::view::FieldLabel("job edge"),
    )?;
    let from = simple_record_fields(&fields[1], "from", 2)?;
    let to = simple_record_fields(&fields[2], "to", 2)?;
    let partitioning = record_string(&fields[4], "partitioning")?;
    let materialization = record_string(&fields[5], "materialization")?;
    validate_partitioning(&partitioning)?;
    validate_materialization(&materialization)?;
    debug_assert_eq!(from.len(), 2);
    debug_assert_eq!(to.len(), 2);
    Ok(StageEdge {
        from_node: required_string(&from[0], "edge from node")?,
        from_port: required_string(&from[1], "edge from port")?,
        to_node: required_string(&to[0], "edge to node")?,
        to_port: required_string(&to[1], "edge to port")?,
        schema_ref: record_optional_ref(&fields[3], "schema")?,
        partitioning,
        materialization,
    })
}
