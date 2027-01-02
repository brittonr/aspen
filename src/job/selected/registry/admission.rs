// r[impl molten.job_dag.selected_sequence]
use super::*;

pub(in super::super) fn validate_graph(nodes: &[JobNode], edges: &[StageEdge], roots: &[String]) -> Result<()> {
    let operations = validate_graph_nodes(nodes)?;
    validate_graph_edges(nodes, edges, &operations)?;
    let mut unique_roots = OrderedSet::new();
    for root in roots {
        if !unique_roots.insert(root) {
            return Err(Failure::invalid_harness("duplicate selected output root"));
        }
    }
    Ok(())
}

fn validate_graph_nodes(nodes: &[JobNode]) -> Result<Vec<String>> {
    let mut operations = Vec::with_capacity(nodes.len());
    for node in nodes {
        ensure_count_at_most(node.id.len(), CountLimit(128), "selected instance identifier bytes")?;
        let (operation, payload) = stage_operation(node)?;
        let signature = simple_record(&node.config, "selected-stage-v2", 3)?;
        if node.kind != stage_kind(&operation)?
            || node.stage_artifact_ref.is_some()
            || required_string(&signature[2], "selected signature")? != stage_signature(&operation)?
        {
            return Err(Failure::invalid_harness("selected stage implementation/signature mismatch"));
        }
        let (inputs, outputs) = stage_ports(&operation);
        if node.input_ports != inputs || node.output_ports != outputs {
            return Err(Failure::invalid_harness("selected stage port direction/signature mismatch"));
        }
        if operation == "source-u64" {
            let items = payload
                .collect_sequence()
                .ok_or_else(|| Failure::invalid_harness("selected source requires u64 sequence"))?;
            ensure_count_at_most(items.len(), CountLimit(MAX_JOB_STAGE_VALUES), "selected source values")?;
            for item in items.iter() {
                required_u64_value(&crate::codec::value_to_iovalue(item), "selected source u64")?;
            }
        } else if payload != crate::codec::sequence(Vec::new()) {
            return Err(Failure::invalid_harness("selected operation has unsupported parameters"));
        }
        operations.push(operation);
    }
    debug_assert_eq!(operations.len(), nodes.len());
    debug_assert!(operations.iter().all(|op| stage_kind(op).is_ok()));
    Ok(operations)
}

fn validate_graph_edges(nodes: &[JobNode], edges: &[StageEdge], operations: &[String]) -> Result<()> {
    let data_schema = sequence_schema()?;
    let control_schema = control_schema()?;
    let mut connections = OrderedSet::new();
    let mut input_counts = OrderedMap::new();
    for edge in edges {
        let from = find_job_node(nodes, &edge.from_node)?;
        let to = find_job_node(nodes, &edge.to_node)?;
        if !from.output_ports.contains(&edge.from_port) || !to.input_ports.contains(&edge.to_port) {
            return Err(Failure::invalid_harness("unknown or reversed selected port"));
        }
        let is_control = edge.from_port == "done" && edge.to_port == "after";
        if (edge.from_port == "done" || edge.to_port == "after") && !is_control {
            return Err(Failure::invalid_harness("selected control/data direction mismatch"));
        }
        let schema = if is_control { &control_schema } else { &data_schema };
        if edge.schema_ref.as_ref() != Some(schema) || edge.partitioning != "single" || edge.materialization != "stream"
        {
            return Err(Failure::invalid_harness("incompatible selected schema or edge profile"));
        }
        if !connections.insert((&edge.from_node, &edge.from_port, &edge.to_node, &edge.to_port)) {
            return Err(Failure::invalid_harness("duplicate selected connection"));
        }
        let count = input_counts.entry((edge.to_node.as_str(), edge.to_port.as_str())).or_insert(0usize);
        *count = count.saturating_add(1);
    }
    for (node, operation) in nodes.iter().zip(operations) {
        let count = input_counts.get(&(node.id.as_str(), "in")).copied().unwrap_or(0);
        if operation != "source-u64" && count == 0 {
            return Err(Failure::invalid_harness("missing required selected input"));
        }
        if matches!(operation.as_str(), "identity-u64" | "partition-even-u64" | "drop-u64") && count > 1 {
            return Err(Failure::invalid_harness("excess selected single-input connections"));
        }
    }
    debug_assert_eq!(connections.len(), edges.len());
    debug_assert_eq!(operations.len(), nodes.len());
    Ok(())
}

pub(in super::super) fn validate_port_metadata(value: &Value<IoValue>) -> Result<()> {
    for node in record_sequence_values(value, "nodes")? {
        let fields = simple_record(&node, "job-node-v1", 11)?;
        for (index, direction) in [(4, "inputs"), (5, "outputs")] {
            for port in record_sequence_values(&fields[index], direction)? {
                let declaration = simple_record(&port, "port", 2)?;
                if declaration[1].collect_simple_record("none", Some(0)).is_none() {
                    return Err(Failure::invalid_harness(
                        "selected port schemas are registry-owned; metadata must be none",
                    ));
                }
            }
        }
    }
    Ok(())
}
