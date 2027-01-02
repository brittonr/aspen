//! Materialize stages: the stage's inputs as one inline sequence, a typed-storage value, or a
//! chunk-manifest object, each write recorded as an effect.

const DEFAULT_FIXED_V1_CHUNK_SIZE: u64 = crate::blocks::DEFAULT_FIXED_V1_CHUNK_SIZE;

const MATERIALIZE_TARGET_ARITY: usize = 3;

#[derive(Debug, Clone)]
struct MaterializeConfig {
    kind: String,
    namespace: Option<String>,
    key: Option<String>,
}

fn materialize_kind(value: &super::super::Value<super::super::IoValue>) -> super::super::Result<String> {
    let kind = super::super::bridge::fields::required_string(value, "materialize kind")?;
    molten_job_dag_core::intake::validate_request_materialization(&kind)
        .map_err(super::super::bridge::convert::denied)?;
    Ok(kind)
}

fn materialize_config(config: &super::super::IoValue) -> super::super::Result<MaterializeConfig> {
    if let Ok(fields) = super::super::bridge::fields::simple_record(config, "materialize", MATERIALIZE_TARGET_ARITY) {
        let kind = materialize_kind(&fields[0])?;
        return Ok(MaterializeConfig {
            kind,
            namespace: Some(super::super::bridge::fields::required_string(&fields[1], "materialize namespace")?),
            key: Some(super::super::bridge::fields::required_string(&fields[2], "materialize key")?),
        });
    }
    let fields = super::super::bridge::fields::simple_record(config, "materialize", 1)?;
    let kind = materialize_kind(&fields[0])?;
    Ok(MaterializeConfig {
        kind,
        namespace: None,
        key: None,
    })
}

/// The manifest-ref output of a chunk-manifest materialization.
fn manifest_output(
    put: &crate::blocks::ChunkPut,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<Vec<super::super::IoValue>> {
    effects.push_item(crate::codec::canonical_hash(&put.receipt_value)?);
    Ok(vec![crate::codec::record("chunk-manifest-ref", vec![crate::codec::string(
        &put.manifest_ref,
    )])])
}

fn unsupported_kind(kind: &str) -> super::super::Failure {
    super::super::Failure::invalid_harness(format!("unsupported materialization kind {kind}"))
}

fn typed_storage_output(
    node: &super::super::JobNode,
    config: MaterializeConfig,
    value: super::super::IoValue,
    options: &super::super::JobRunOptions<'_>,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<Vec<super::super::IoValue>> {
    let namespace = config
        .namespace
        .ok_or_else(|| super::super::Failure::invalid_harness("typed-storage materialization requires namespace"))?;
    let key = config
        .key
        .ok_or_else(|| super::super::Failure::invalid_harness("typed-storage materialization requires key"))?;
    let admission = crate::cells::Admission::local_fixture(&format!("job:{namespace}:{key}"));
    let put = crate::cells::put_value(options.storage_root, &crate::cells::PutInput {
        namespace,
        key,
        schema_ref: None,
        value,
        producer_ref: super::super::bridge::fields::local_ref(
            "job-materialize-producer",
            crate::codec::FieldLabel(&node.id),
        ),
        policy_refs: node.policy_refs.clone(),
        evidence_refs: node.evidence_refs.clone(),
        admission,
    })?;
    effects.push_item(crate::codec::canonical_hash(&put.receipt_value)?);
    debug_assert!(!node.id.is_empty());
    debug_assert!(effects.item_count() > 0);
    Ok(vec![put.typed_ref_value])
}

pub(in super::super) fn execute_materialize(
    node: &super::super::JobNode,
    inputs: &[super::super::IoValue],
    options: &super::super::JobRunOptions<'_>,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<Vec<super::super::IoValue>> {
    let config = materialize_config(&node.config)?;
    let value = crate::codec::sequence(inputs.to_vec());
    debug_assert!(!node.id.is_empty());
    debug_assert!(!config.kind.is_empty());
    match config.kind.as_str() {
        "inline" => Ok(vec![value]),
        "typed-storage" => typed_storage_output(node, config, value, options, effects),
        "chunk-manifest" => {
            let bytes = crate::codec::canonical_bytes(&value)?;
            let put = crate::blocks::put_bytes(
                options.chunk_root,
                "job-materialization",
                &bytes,
                DEFAULT_FIXED_V1_CHUNK_SIZE,
            )?;
            manifest_output(&put, effects)
        }
        other => Err(unsupported_kind(other)),
    }
}

pub(in super::super) fn execute_materialize_with_capabilities(
    node: &super::super::JobNode,
    inputs: &[super::super::IoValue],
    options: &super::super::runner::pipeline::CapabilityJobRunOptions<'_>,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<Vec<super::super::IoValue>> {
    let config = materialize_config(&node.config)?;
    let value = crate::codec::sequence(inputs.to_vec());
    debug_assert!(!node.id.is_empty());
    debug_assert!(!config.kind.is_empty());
    match config.kind.as_str() {
        "inline" => Ok(vec![value]),
        "typed-storage" => Err(super::super::Failure::invalid_harness(
            "typed-storage job materialization requires a capability-aware typed storage adapter",
        )),
        "chunk-manifest" => {
            let bytes = crate::codec::canonical_bytes(&value)?;
            let put = crate::blocks::put_bytes_with_root(
                options.chunk_root,
                "job-materialization",
                &bytes,
                DEFAULT_FIXED_V1_CHUNK_SIZE,
            )?;
            manifest_output(&put, effects)
        }
        other => Err(unsupported_kind(other)),
    }
}
