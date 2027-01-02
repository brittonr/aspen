//! Builders for canonical job nodes, edges, graphs, and built-in stage operations.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub fn stage_node_value(input: NodeValueInput<'_>, order: &impl AmbientTokenOrder) -> Result<PackedValue> {
    validate_node_id(input.id)?;
    validate_stage_kind(input.kind)?;
    validate_optional_ref(input.stage_artifact_ref, "job stage artifact ref")?;
    validate_refs(input.effect_manifest_refs, "job node effect manifest ref")?;
    validate_refs(input.policy_refs, "job node policy ref")?;
    validate_refs(input.evidence_refs, "job node evidence ref")?;
    reject_mobile_closure_config(&input.config, order)?;
    debug_assert!(!input.id.is_empty());
    debug_assert!(!input.kind.is_empty());
    Ok(record("job-node-v1", vec![
        string(molten_preserves_core::schema::JOB_DAG_NODE_SCHEMA),
        record("id", vec![string(input.id)]),
        record("kind", vec![string(input.kind)]),
        record("stage-artifact", vec![optional_ref_value(input.stage_artifact_ref)]),
        record("inputs", vec![ports_sequence(input.input_ports)]),
        record("outputs", vec![ports_sequence(input.output_ports)]),
        record("config", vec![input.config]),
        record("effects", vec![sorted_refs_value(input.effect_manifest_refs)]),
        record("policy", vec![sorted_refs_value(input.policy_refs)]),
        record("evidence", vec![sorted_refs_value(input.evidence_refs)]),
        passing_checks(&[
            "stage-artifact-not-closure",
            "bounded-stage-kind",
            "explicit-effect-boundary",
        ]),
    ]))
}

pub fn stage_edge_value(input: EdgeValueInput<'_>) -> Result<PackedValue> {
    validate_node_id(input.from_node)?;
    validate_node_id(input.to_node)?;
    validate_non_empty(input.from_port, molten_preserves_core::view::FieldLabel("job edge from port"))?;
    validate_non_empty(input.to_port, molten_preserves_core::view::FieldLabel("job edge to port"))?;
    validate_optional_ref(input.schema_ref, "job edge schema ref")?;
    validate_partitioning(input.partitioning)?;
    validate_materialization(input.materialization)?;
    Ok(record("job-edge-v1", vec![
        string(molten_preserves_core::schema::JOB_DAG_EDGE_SCHEMA),
        record("from", vec![string(input.from_node), string(input.from_port)]),
        record("to", vec![string(input.to_node), string(input.to_port)]),
        record("schema", vec![optional_ref_value(input.schema_ref)]),
        record("partitioning", vec![string(input.partitioning)]),
        record("materialization", vec![string(input.materialization)]),
        passing_checks(&["schema-bound", "canonical-edge", "explicit-materialization"]),
    ]))
}

pub fn workflow_value(input: WorkflowValueInput<'_>) -> Result<PackedValue> {
    validate_refs(input.schema_refs, "job schema ref")?;
    validate_refs(input.effect_manifest_refs, "job effect manifest ref")?;
    validate_refs(input.policy_refs, "job policy ref")?;
    validate_refs(input.evidence_refs, "job evidence ref")?;
    debug_assert!(input.schema_refs.iter().all(|item| !item.is_empty()));
    debug_assert!(input.policy_refs.iter().all(|item| !item.is_empty()));
    Ok(record("job-dag-v1", vec![
        string(molten_preserves_core::schema::JOB_DAG_SCHEMA),
        record("version", vec![string("v1")]),
        record("nodes", vec![sequence(input.nodes)]),
        record("edges", vec![sequence(input.edges)]),
        record("outputs", vec![strings_value(input.output_roots)]),
        record("schemas", vec![sorted_refs_value(input.schema_refs)]),
        record("effect-manifests", vec![sorted_refs_value(input.effect_manifest_refs)]),
        record("policies", vec![sorted_refs_value(input.policy_refs)]),
        record("evidence", vec![sorted_refs_value(input.evidence_refs)]),
        passing_checks(&[
            "canonical-dag",
            "no-name-identity",
            "stage-artifacts-explicit",
            "deterministic-local-profile",
        ]),
    ]))
}

pub fn builtin_stage_operation_value(operation: &str) -> Result<PackedValue> {
    validate_stage_operation(operation)?;
    Ok(record("job-stage-operation-v1", vec![
        string(molten_preserves_core::schema::JOB_STAGE_OPERATION_SCHEMA),
        record("operation", vec![string(operation)]),
        passing_checks(&["bounded-built-in", "no-mobile-closure", "canonical-operation"]),
    ]))
}

pub fn builtin_stage_operation_ref(operation: &str) -> Result<String> {
    Ok(canonical_hash(&builtin_stage_operation_value(operation)?))
}
