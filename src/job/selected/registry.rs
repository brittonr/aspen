use super::*;

pub const SELECTED_SEQUENCE_PROFILE: &str = "selected-sequence-v2";

fn value_schema(kind: &str) -> Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("job-value-schema-v2", vec![crate::codec::string(kind)]))
}

/// Closed value schema; identity is canonical Preserves, not a producer's assertion.
pub fn sequence_schema() -> Result<String> {
    value_schema("sequence-u64")
}

pub fn control_schema() -> Result<String> {
    value_schema("unit-control")
}

pub(super) fn stage_operation(node: &JobNode) -> Result<(String, IoValue)> {
    let fields = simple_record(&node.config, "selected-stage-v2", 3)?;
    Ok((required_string(&fields[0], "selected operation")?, crate::codec::value_to_iovalue(&fields[1])))
}

pub(super) fn stage_kind(operation: &str) -> Result<&'static str> {
    match operation {
        "source-u64" => Ok("source"),
        "identity-u64" | "concat-u64" | "partition-even-u64" => Ok("map"),
        "drop-u64" => Ok("filter"),
        "sum-u64" => Ok("reduce"),
        _ => Err(Failure::invalid_harness("unsupported selected stage/profile")),
    }
}

pub(super) fn stage_ports(operation: &str) -> (Vec<String>, Vec<String>) {
    let inputs = if operation == "source-u64" {
        vec!["after".into()]
    } else {
        vec!["in".into(), "after".into()]
    };
    let outputs = if operation == "partition-even-u64" {
        vec!["left".into(), "right".into(), "done".into()]
    } else {
        vec!["out".into(), "done".into()]
    };
    (inputs, outputs)
}

/// Exact signature includes implementation text, schemas, ordering and usage rules.
pub fn stage_signature(operation: &str) -> Result<String> {
    let kind = stage_kind(operation)?;
    let (inputs, outputs) = stage_ports(operation);
    crate::codec::canonical_hash(&crate::codec::record("job-stage-signature-v2", vec![
        crate::codec::string(SELECTED_SEQUENCE_PROFILE),
        crate::codec::string(kind),
        crate::codec::string(operation),
        refs_sequence(&inputs),
        refs_sequence(&outputs),
        crate::codec::string(sequence_schema()?),
        crate::codec::string(control_schema()?),
        crate::codec::string(
            "required-in;identity/partition/drop-single;concat/sum-many;after-optional-many;closed-copy-drop;lexical-to/from/port;duplicates-denied",
        ),
        crate::codec::string(include_str!("routing.rs")),
        crate::codec::string(include_str!("registry.rs")),
        crate::codec::string(include_str!("registry/admission.rs")),
    ]))
}

#[derive(Clone, Copy)]
pub struct StageNodeIdentity<'a> {
    pub id: &'a str,
    pub operation: &'a str,
}

pub fn stage_node_value(identity: StageNodeIdentity<'_>, payload: IoValue) -> Result<IoValue> {
    ensure_count_at_most(identity.id.len(), CountLimit(128), "selected instance identifier bytes")?;
    let (inputs, outputs) = stage_ports(identity.operation);
    let signature = stage_signature(identity.operation)?;
    debug_assert!(!inputs.is_empty());
    debug_assert!(!signature.is_empty());
    job_node_value(NodeValueInput {
        id: identity.id,
        kind: stage_kind(identity.operation)?,
        stage_artifact_ref: None,
        input_ports: &inputs,
        output_ports: &outputs,
        config: crate::codec::record("selected-stage-v2", vec![
            crate::codec::string(identity.operation),
            payload,
            crate::codec::string(signature),
        ]),
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
}

pub fn stage_dag_value(input: DagValueInput<'_>) -> Result<IoValue> {
    let legacy = job_dag_value(input)?;
    let fields = simple_record(&legacy, "job-dag-v1", 10)?;
    let mut values: Vec<_> = fields.fields_iter().map(crate::codec::value_to_iovalue).collect();
    values[0] = crate::codec::string("molten.job-dag.selected-sequence.v2");
    values[1] = crate::codec::record("version", vec![crate::codec::string(SELECTED_SEQUENCE_PROFILE)]);
    let value = crate::codec::record("job-dag-v2", values);
    parse_job_dag_value(&value)?;
    Ok(value)
}

#[path = "registry/admission.rs"]
pub(super) mod admission;
