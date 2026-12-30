//! Executing one stage: the bounded built-in map, filter, and reduce operations, sources and
//! materializations through the run's node state, and the stage receipt.

const LOCAL_STAGE_CHECKS: &[(&str, &str)] = &[
    ("deterministic-stage", "pass"),
    ("explicit-effect-boundary", "pass"),
    ("no-mobile-closures", "pass"),
];

const CAPABILITY_STAGE_CHECKS: &[(&str, &str)] = &[
    ("deterministic-stage", "pass"),
    ("explicit-effect-boundary", "pass"),
    ("no-mobile-closures", "pass"),
    ("capability-rooted-node-state", "pass"),
];

/// A built-in stage operation and its optional argument.
#[derive(Debug, Clone)]
pub(in super::super) struct StageOperation {
    pub(in super::super) name: String,
    argument: Option<super::super::IoValue>,
}

/// The node state a run reads sources from and materializes into.
trait NodeState {
    /// The checks every stage receipt of the run carries.
    const CHECKS: &'static [(&'static str, &'static str)];
    fn source(
        &self,
        node: &super::super::JobNode,
        effects: &mut impl crate::bounded::VecSink<String>,
    ) -> super::super::Result<Vec<super::super::IoValue>>;

    fn materialize(
        &self,
        node: &super::super::JobNode,
        inputs: &[super::super::IoValue],
        effects: &mut impl crate::bounded::VecSink<String>,
    ) -> super::super::Result<Vec<super::super::IoValue>>;
}

impl NodeState for super::super::JobRunOptions<'_> {
    const CHECKS: &'static [(&'static str, &'static str)] = LOCAL_STAGE_CHECKS;
    fn source(
        &self,
        node: &super::super::JobNode,
        effects: &mut impl crate::bounded::VecSink<String>,
    ) -> super::super::Result<Vec<super::super::IoValue>> {
        super::super::runner::ingest::execute_source(node, self, effects)
    }

    fn materialize(
        &self,
        node: &super::super::JobNode,
        inputs: &[super::super::IoValue],
        effects: &mut impl crate::bounded::VecSink<String>,
    ) -> super::super::Result<Vec<super::super::IoValue>> {
        super::super::runner::emit::execute_materialize(node, inputs, self, effects)
    }
}

impl NodeState for super::super::runner::pipeline::CapabilityJobRunOptions<'_> {
    const CHECKS: &'static [(&'static str, &'static str)] = CAPABILITY_STAGE_CHECKS;
    fn source(
        &self,
        node: &super::super::JobNode,
        effects: &mut impl crate::bounded::VecSink<String>,
    ) -> super::super::Result<Vec<super::super::IoValue>> {
        super::super::runner::ingest::execute_source_with_capabilities(node, self, effects)
    }

    fn materialize(
        &self,
        node: &super::super::JobNode,
        inputs: &[super::super::IoValue],
        effects: &mut impl crate::bounded::VecSink<String>,
    ) -> super::super::Result<Vec<super::super::IoValue>> {
        super::super::runner::emit::execute_materialize_with_capabilities(node, inputs, self, effects)
    }
}

pub(in super::super) fn execute_stage(
    dag: &super::super::JobDag,
    request: &super::super::JobOutputRequest,
    node: &super::super::JobNode,
    inputs: &[super::super::IoValue],
    options: &super::super::JobRunOptions<'_>,
) -> super::super::Result<super::super::JobStageRun> {
    execute_in(dag, request, node, inputs, options)
}

pub(in super::super) fn execute_stage_with_capabilities(
    dag: &super::super::JobDag,
    request: &super::super::JobOutputRequest,
    node: &super::super::JobNode,
    inputs: &[super::super::IoValue],
    options: &super::super::runner::pipeline::CapabilityJobRunOptions<'_>,
) -> super::super::Result<super::super::JobStageRun> {
    execute_in(dag, request, node, inputs, options)
}

fn execute_in<S: NodeState>(
    dag: &super::super::JobDag,
    request: &super::super::JobOutputRequest,
    node: &super::super::JobNode,
    inputs: &[super::super::IoValue],
    state: &S,
) -> super::super::Result<super::super::JobStageRun> {
    let mut effects = Vec::new();
    let output_values = stage_outputs(dag, node, inputs, state, &mut effects)?;
    let output_refs = super::super::runner::caching::refs_for_values(&output_values)?;
    let operation = if node.kind == "materialize" {
        "materialize"
    } else {
        "stage"
    };
    let receipt_value =
        super::super::facade::outcomes::job_receipt_value(molten_job_dag_core::outcomes::JobReceiptInput {
            operation,
            decision: "pass",
            job_ref: Some(&dag.job_ref),
            request_ref: Some(&request.request_ref),
            stage_id: Some(&node.id),
            input_refs: &super::super::runner::caching::refs_for_values(inputs)?,
            output_refs: &output_refs,
            cache_ref: None,
            effect_refs: &effects,
            policy_refs: &super::super::facade::topology::combined_policy_refs(dag, request, Some(node)),
            evidence_refs: &node.evidence_refs,
            diagnostics: &[],
            checks: S::CHECKS,
        })?;
    Ok(super::super::JobStageRun {
        node_id: node.id.clone(),
        output_values,
        output_refs,
        receipt_value,
    })
}

fn stage_outputs(
    dag: &super::super::JobDag,
    node: &super::super::JobNode,
    inputs: &[super::super::IoValue],
    state: &impl NodeState,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<Vec<super::super::IoValue>> {
    if dag.version == super::super::SELECTED_SEQUENCE_PROFILE {
        return super::super::selected_routing::execute_selected_stage(node, inputs);
    }
    match node.kind.as_str() {
        "source" => state.source(node, effects),
        "map" => execute_map(node, inputs),
        "filter" => execute_filter(node, inputs),
        "reduce" => execute_reduce(node, inputs),
        "materialize" => state.materialize(node, inputs, effects),
        _ => Err(super::super::MoltenError::invalid_harness(format!("unsupported job stage kind {}", node.kind))),
    }
}

fn validated_name(value: &super::super::Value<super::super::IoValue>) -> super::super::Result<String> {
    let name = super::super::bridge::fields::required_string(value, "stage operation")?;
    molten_job_dag_core::graph::validate_stage_operation(&name).map_err(super::super::bridge::convert::denied)?;
    Ok(name)
}

/// The `<op name argument>` or `<op name>` operation of a stage config.
pub(in super::super) fn stage_operation(config: &super::super::IoValue) -> super::super::Result<StageOperation> {
    if let Ok(fields) = super::super::bridge::fields::simple_record(config, "op", 2) {
        let name = validated_name(&fields[0])?;
        let argument = Some(crate::codec::value_to_iovalue(&fields[1]));
        return Ok(StageOperation { name, argument });
    }
    let fields = super::super::bridge::fields::simple_record(config, "op", 1)?;
    let name = validated_name(&fields[0])?;
    Ok(StageOperation { name, argument: None })
}

/// The operation's string label argument, refused with `missing` or `not_string`.
fn label_argument(op: &StageOperation, missing: &str, not_string: &str) -> super::super::Result<String> {
    op.argument
        .as_ref()
        .ok_or_else(|| super::super::MoltenError::invalid_harness(missing))?
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| super::super::MoltenError::invalid_harness(not_string))
}

fn execute_map(
    node: &super::super::JobNode,
    inputs: &[super::super::IoValue],
) -> super::super::Result<Vec<super::super::IoValue>> {
    let op = stage_operation(&node.config)?;
    super::super::bridge::fields::ensure_count_at_most(
        inputs.len(),
        super::super::bridge::fields::MAX_JOB_STAGE_VALUES,
        "map input values",
    )?;
    let mut output = Vec::with_capacity(inputs.len());
    for value in inputs {
        super::super::bridge::fields::push_bounded(
            &mut output,
            apply_map_op(&op, value)?,
            super::super::bridge::fields::MAX_JOB_STAGE_VALUES,
            "map output values",
        )?;
    }
    Ok(output)
}

fn apply_map_op(op: &StageOperation, value: &super::super::IoValue) -> super::super::Result<super::super::IoValue> {
    match op.name.as_str() {
        "identity" => Ok(value.clone()),
        "wrap" | "tag-record" => {
            let label =
                label_argument(op, "wrap operation requires label argument", "wrap operation label must be a string")?;
            Ok(crate::codec::record("wrapped", vec![crate::codec::string(&label), value.clone()]))
        }
        "project-field" => {
            let label = label_argument(
                op,
                "project-field operation requires label argument",
                "project-field label must be a string",
            )?;
            let fields = value.collect_simple_record(&label, Some(1)).ok_or_else(|| {
                super::super::MoltenError::invalid_harness(format!("project-field did not match record label {label}"))
            })?;
            Ok(crate::codec::value_to_iovalue(&fields[0]))
        }
        other => Err(super::super::MoltenError::invalid_harness(format!("unsupported map operation {other}"))),
    }
}

fn apply_filter_op(op: &StageOperation, value: &super::super::IoValue) -> super::super::Result<bool> {
    match op.name.as_str() {
        "keep-all" => Ok(true),
        "drop-all" => Ok(false),
        "equals" => Ok(op.argument.as_ref().is_some_and(|expected| expected == value)),
        "match-record" => {
            let label = label_argument(
                op,
                "match-record operation requires label argument",
                "match-record label must be a string",
            )?;
            Ok(value.collect_simple_record(&label, None).is_some())
        }
        other => Err(super::super::MoltenError::invalid_harness(format!("unsupported filter operation {other}"))),
    }
}

fn execute_filter(
    node: &super::super::JobNode,
    inputs: &[super::super::IoValue],
) -> super::super::Result<Vec<super::super::IoValue>> {
    let op = stage_operation(&node.config)?;
    let mut output = Vec::new();
    for value in inputs {
        if apply_filter_op(&op, value)? {
            super::super::bridge::fields::push_bounded(
                &mut output,
                value.clone(),
                super::super::bridge::fields::MAX_JOB_STAGE_VALUES,
                "filter output values",
            )?;
        }
    }
    Ok(output)
}

fn execute_reduce(
    node: &super::super::JobNode,
    inputs: &[super::super::IoValue],
) -> super::super::Result<Vec<super::super::IoValue>> {
    let op = stage_operation(&node.config)?;
    match op.name.as_str() {
        "count" => {
            let count = super::super::bridge::fields::usize_to_u64(inputs.len(), "count reducer input count")?;
            Ok(vec![crate::codec::u64_value(count)])
        }
        "sum-u64" | "sum-integers" => sum_u64(inputs),
        "concat-lists" => concat_lists(inputs),
        other => Err(super::super::MoltenError::invalid_harness(format!("unsupported reduce operation {other}"))),
    }
}

fn sum_u64(inputs: &[super::super::IoValue]) -> super::super::Result<Vec<super::super::IoValue>> {
    let mut sum = 0_u64;
    for value in inputs {
        sum = sum
            .checked_add(super::super::bridge::fields::required_u64_value(value, "sum-u64 input")?)
            .ok_or_else(|| super::super::MoltenError::invalid_harness("sum-u64 reducer overflowed u64"))?;
    }
    Ok(vec![crate::codec::u64_value(sum)])
}

fn concat_lists(inputs: &[super::super::IoValue]) -> super::super::Result<Vec<super::super::IoValue>> {
    let mut values = Vec::new();
    for value in inputs {
        let Some(items) = value.collect_sequence() else {
            return Err(super::super::MoltenError::invalid_harness("concat-lists reducer requires sequence inputs"));
        };
        for item in items.iter() {
            super::super::bridge::fields::push_bounded(
                &mut values,
                crate::codec::value_to_iovalue(item),
                super::super::bridge::fields::MAX_JOB_STAGE_VALUES,
                "concat-list output values",
            )?;
        }
    }
    Ok(vec![crate::codec::sequence(values)])
}
