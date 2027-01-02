//! Stage memoization in the eval cache: the stage key over the graph, request, stage signature,
//! inputs, and config; memo hits revalidated against current policy; misses executed and stored.

pub const JOB_TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");

mod io;

/// The fixed refs every stage key depends on: the job, the request, and the stage signature.
const FIXED_DEPENDENCY_REFS: usize = 3;

/// One stage's memo lookup or store under its cache key.
struct StageMemo<'a> {
    dag: &'a super::super::JobDag,
    request: &'a super::super::JobOutputRequest,
    node: &'a super::super::JobNode,
    inputs: &'a [super::super::IoValue],
    cache_root: &'a super::super::FilePath,
    key_input: &'a crate::memo::KeyInput,
    key_ref: &'a str,
}

pub(in super::super) fn refs_for_values(values: &[super::super::IoValue]) -> super::super::Result<Vec<String>> {
    super::super::bridge::fields::ensure_count_at_most(
        values.len(),
        super::super::bridge::fields::CountLimit(super::super::bridge::fields::MAX_JOB_STAGE_VALUES),
        "job values to hash",
    )?;
    let mut refs = Vec::with_capacity(values.len());
    for value in values {
        super::super::bridge::fields::push_bounded(
            &mut refs,
            crate::codec::canonical_hash(value)?,
            super::super::bridge::fields::MAX_JOB_REFS,
            "job value refs",
        )?;
    }
    Ok(refs)
}

/// The tool ref every stage memo key binds: the job runner's name and `JOB_TOOL_VERSION`.
pub(in super::super) fn job_tool_ref() -> super::super::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("job-dag-tool-v1", vec![
        crate::codec::string("molten-job-dag"),
        crate::codec::string(JOB_TOOL_VERSION),
    ]))
}

fn stage_artifact_or_builtin_ref(node: &super::super::JobNode) -> super::super::Result<String> {
    if let Some(stage_artifact_ref) = node.stage_artifact_ref.as_ref() {
        return Ok(stage_artifact_ref.clone());
    }
    match node.kind.as_str() {
        "source" => super::super::facade::topology::builtin_stage_operation_ref("source"),
        "materialize" => super::super::facade::topology::builtin_stage_operation_ref("materialize"),
        "map" | "filter" | "reduce" => super::super::facade::topology::builtin_stage_operation_ref(
            &super::super::runner::operators::stage_operation(&node.config)?.name,
        ),
        other => Err(super::super::Failure::invalid_harness(format!("unsupported stage kind {other}"))),
    }
}

/// The stage's signature: the selected registry's for a selected-sequence graph, else its
/// artifact or built-in operation ref.
fn stage_signature_ref(dag: &super::super::JobDag, node: &super::super::JobNode) -> super::super::Result<String> {
    if dag.version == super::super::SELECTED_SEQUENCE_PROFILE {
        return super::super::stage_signature(&super::super::selected_registry::stage_operation(node)?.0);
    }
    stage_artifact_or_builtin_ref(node)
}

fn dependency_refs(
    dag: &super::super::JobDag,
    request: &super::super::JobOutputRequest,
    node: &super::super::JobNode,
    stage_artifact_ref: &str,
    input_refs: Vec<String>,
) -> super::super::Result<Vec<String>> {
    let dependency_slots = FIXED_DEPENDENCY_REFS
        .saturating_add(input_refs.len())
        .saturating_add(node.stage_artifact_ref.iter().count())
        .saturating_add(node.effect_manifest_refs.len())
        .saturating_add(node.evidence_refs.len());
    super::super::bridge::fields::ensure_count_at_most(
        dependency_slots,
        super::super::bridge::fields::CountLimit(super::super::bridge::fields::MAX_JOB_REFS),
        "job stage dependency refs",
    )?;
    let mut refs = Vec::with_capacity(dependency_slots);
    refs.push(dag.job_ref.clone());
    refs.push(request.request_ref.clone());
    refs.push(stage_artifact_ref.to_string());
    refs.extend(input_refs);
    refs.extend(node.stage_artifact_ref.iter().cloned());
    refs.extend(node.effect_manifest_refs.iter().cloned());
    refs.extend(node.evidence_refs.iter().cloned());
    debug_assert_eq!(refs.len(), dependency_slots);
    debug_assert!(refs.len() <= super::super::bridge::fields::MAX_JOB_REFS);
    Ok(super::super::bridge::fields::sorted_unique(&refs))
}

fn stage_input_ref(
    dag: &super::super::JobDag,
    request: &super::super::JobOutputRequest,
    node: &super::super::JobNode,
    stage_artifact_ref: &str,
    inputs: &[super::super::IoValue],
) -> super::super::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("job-stage-input-v1", vec![
        crate::codec::record("job", vec![crate::codec::string(&dag.job_ref)]),
        crate::codec::record("request", vec![crate::codec::string(&request.request_ref)]),
        crate::codec::record("stage", vec![crate::codec::string(&node.id)]),
        crate::codec::record("stage-artifact", vec![crate::codec::string(stage_artifact_ref)]),
        crate::codec::record("inputs", vec![crate::codec::sequence(inputs.to_vec())]),
        crate::codec::record("config", vec![node.config.clone()]),
    ]))
}

fn assumption_refs(
    dag: &super::super::JobDag,
    request: &super::super::JobOutputRequest,
    node: &super::super::JobNode,
) -> super::super::Result<Vec<String>> {
    let assumption_slots = dag
        .schema_refs
        .len()
        .saturating_add(node.effect_manifest_refs.len())
        .saturating_add(request.seed_config_ref.iter().count())
        .saturating_add(1);
    super::super::bridge::fields::ensure_count_at_most(
        assumption_slots,
        super::super::bridge::fields::CountLimit(super::super::bridge::fields::MAX_JOB_REFS),
        "job stage assumption refs",
    )?;
    let mut assumptions = Vec::with_capacity(assumption_slots);
    assumptions.extend(dag.schema_refs.iter().cloned());
    assumptions.extend(node.effect_manifest_refs.iter().cloned());
    assumptions.extend(request.seed_config_ref.iter().cloned());
    assumptions.push(crate::codec::canonical_hash(&node.config)?);
    Ok(super::super::bridge::fields::sorted_unique(&assumptions))
}

pub(in super::super) fn stage_cache_key_input(
    dag: &super::super::JobDag,
    request: &super::super::JobOutputRequest,
    node: &super::super::JobNode,
    inputs: &[super::super::IoValue],
) -> super::super::Result<crate::memo::KeyInput> {
    let input_refs = refs_for_values(inputs)?;
    let stage_artifact_ref = stage_signature_ref(dag, node)?;
    let dependency_refs = dependency_refs(dag, request, node, &stage_artifact_ref, input_refs)?;
    let dependency_closure_hash =
        crate::codec::canonical_hash(&crate::codec::record("job-stage-dependency-closure", vec![
            super::super::bridge::fields::refs_sequence(&dependency_refs),
        ]))?;
    let input_ref = stage_input_ref(dag, request, node, &stage_artifact_ref, inputs)?;
    let assumption_refs = assumption_refs(dag, request, node)?;
    debug_assert!(!dependency_closure_hash.is_empty());
    debug_assert!(!input_ref.is_empty());
    Ok(crate::memo::KeyInput {
        operation: super::super::JOB_CACHE_OPERATION.to_string(),
        version: "v1".to_string(),
        input_ref,
        dependency_closure_hash,
        dependency_refs,
        artifact_refs: node.stage_artifact_ref.iter().cloned().collect(),
        schema_refs: dag.schema_refs.clone(),
        handler_profile_ref: request.handler_profile_ref.clone(),
        policy_refs: super::super::facade::topology::combined_policy_refs(dag, request, Some(node)),
        capability_refs: Vec::new(),
        revocation_refs: Vec::new(),
        resource_refs: Vec::new(),
        effect_manifest_refs: node.effect_manifest_refs.clone(),
        tool_ref: job_tool_ref()?,
        tool_version: JOB_TOOL_VERSION.to_string(),
        assumption_refs,
        ..crate::memo::KeyInput::default()
    })
}

pub(in super::super) fn run_stage_with_cache(
    dag: &super::super::JobDag,
    request: &super::super::JobOutputRequest,
    node: &super::super::JobNode,
    inputs: &[super::super::IoValue],
    options: &super::super::JobRunOptions<'_>,
) -> super::super::Result<super::super::JobStageRun> {
    let is_cacheable = node.kind != "materialize";
    let key_input = stage_cache_key_input(dag, request, node, inputs)?;
    let key_value = crate::memo::key_value(&key_input)?;
    let key = crate::memo::parse_key(&key_value)?;
    debug_assert!(!key.key_ref.is_empty());
    debug_assert_eq!(is_cacheable, node.kind != "materialize");
    let memo = StageMemo {
        dag,
        request,
        node,
        inputs,
        cache_root: options.cache_root,
        key_input: &key_input,
        key_ref: &key.key_ref,
    };
    if is_cacheable && let Some(hit) = self::io::stage_memo_hit(&memo)? {
        return Ok(hit);
    }
    let stage = super::super::runner::operators::execute_stage(dag, request, node, inputs, options)?;
    if is_cacheable {
        return self::io::stage_memo_store(&memo, stage);
    }
    Ok(stage)
}
