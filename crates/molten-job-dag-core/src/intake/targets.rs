//! Output requests: which roots to materialize, and how.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const OUTPUT_REQUEST_ARITY: u64 = 8;

pub fn output_request_value(input: OutputRequestValueInput<'_>) -> Result<PackedValue> {
    validate_ref(input.dag_ref, molten_preserves_core::view::FieldLabel("job output request dag ref"))?;
    validate_node_ids(input.roots)?;
    validate_request_materialization(input.materialization)?;
    validate_refs(input.policy_refs, "job output request policy ref")?;
    validate_optional_ref(input.handler_profile_ref, "job output request handler profile ref")?;
    validate_optional_ref(input.seed_config_ref, "job output request seed config ref")?;
    Ok(record("job-output-request-v1", vec![
        string(molten_preserves_core::schema::JOB_DAG_OUTPUT_REQUEST_SCHEMA),
        record("dag", vec![string(input.dag_ref)]),
        record("roots", vec![strings_value(input.roots)]),
        record("materialization", vec![string(input.materialization)]),
        record("policy", vec![sorted_refs_value(input.policy_refs)]),
        record("handler-profile", vec![optional_ref_value(input.handler_profile_ref)]),
        record("seed-config", vec![optional_ref_value(input.seed_config_ref)]),
        passing_checks(&["request-ref-bound", "full-ref-identity", "deterministic-inputs-bound"]),
    ]))
}

/// Parse an output request bound to the graph `expected_dag_ref`.
pub fn parse_output_request_value(value: &PackedValue, expected_dag_ref: &str) -> Result<OutputRequest> {
    let fields = top_record(value, "job-output-request-v1", OUTPUT_REQUEST_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_DAG_OUTPUT_REQUEST_SCHEMA,
        molten_preserves_core::view::FieldLabel("job output request"),
    )?;
    let dag_ref = record_ref(&fields[1], "dag")?;
    if dag_ref != expected_dag_ref {
        return Err(WorkflowError::rejected(format!(
            "job output request dag ref {dag_ref} does not match job {expected_dag_ref}"
        )));
    }
    let roots = record_node_id_sequence(&fields[2], "roots")?;
    let materialization = record_string(&fields[3], "materialization")?;
    validate_request_materialization(&materialization)?;
    let checks = parse_checks(&fields[7])?;
    require_check(&checks, "request-ref-bound", molten_preserves_core::view::FieldLabel("job output request"))?;
    debug_assert_eq!(dag_ref, expected_dag_ref);
    debug_assert!(!materialization.is_empty());
    Ok(OutputRequest {
        request_ref: canonical_hash(value),
        dag_ref,
        roots,
        materialization,
        policy_refs: record_ref_sequence(&fields[4], "policy")?,
        handler_profile_ref: record_optional_ref(&fields[5], "handler-profile")?,
        seed_config_ref: record_optional_ref(&fields[6], "seed-config")?,
        value: value.clone(),
    })
}

/// The inline output request a graph runs under when the caller names none: its declared roots
/// (or its sinks), under its own policy refs.
pub fn default_output_request<V>(dag: &crate::graph::WorkflowTopology<V>) -> Result<OutputRequest> {
    let roots = if dag.output_roots.is_empty() {
        crate::ordering::sink_nodes(dag)?
    } else {
        dag.output_roots.clone()
    };
    let value = output_request_value(OutputRequestValueInput {
        dag_ref: &dag.job_ref,
        roots: &roots,
        materialization: "inline",
        policy_refs: &dag.policy_refs,
        handler_profile_ref: None,
        seed_config_ref: None,
    })?;
    parse_output_request_value(&value, &dag.job_ref)
}

/// The roots a request materializes: its own, or the graph's sinks when it names none.
pub fn requested_roots<V>(
    dag: &crate::graph::WorkflowTopology<V>,
    request: &OutputRequest<impl Sized>,
) -> Result<Vec<String>> {
    let roots = if request.roots.is_empty() {
        crate::ordering::sink_nodes(dag)?
    } else {
        request.roots.clone()
    };
    ensure_count_at_most(roots.len(), MAX_JOB_ROOTS, "job output roots")?;
    Ok(roots)
}

/// Refuse a request root that is not a node of the graph.
pub fn validate_root_nodes<V>(dag: &crate::graph::WorkflowTopology<V>, roots: &[String]) -> Result<()> {
    let node_ids = dag.nodes.iter().map(|node| node.id.as_str()).collect::<alloc::collections::BTreeSet<_>>();
    match roots.iter().find(|root| !node_ids.contains(root.as_str())) {
        Some(root) => Err(WorkflowError::rejected(format!("job output root {root} is not a node"))),
        None => Ok(()),
    }
}
