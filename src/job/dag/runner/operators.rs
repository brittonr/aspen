//! Executing one stage: the bounded built-in map, filter, and reduce operations, sources and
//! materializations through the run's node state, and the stage receipt.

mod builtins;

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
    debug_assert_eq!(output_refs.len(), output_values.len());
    debug_assert!(!node.id.is_empty());
    let operation = if node.kind == "materialize" {
        "materialize"
    } else {
        "stage"
    };
    let receipt_value =
        super::super::facade::outcomes::job_receipt_value(molten_job_dag_core::outcomes::WorkflowReceiptInput {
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
        return super::super::steer::execute_selected_stage(node, inputs);
    }
    match node.kind.as_str() {
        "source" => state.source(node, effects),
        "map" => self::builtins::execute_map(node, inputs),
        "filter" => self::builtins::execute_filter(node, inputs),
        "reduce" => self::builtins::execute_reduce(node, inputs),
        "materialize" => state.materialize(node, inputs, effects),
        _ => Err(super::super::Failure::invalid_harness(format!("unsupported job stage kind {}", node.kind))),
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

struct LabelErrors<'a> {
    missing: &'a str,
    not_string: &'a str,
}

/// The operation's string label argument, refused with `missing` or `not_string`.
fn label_argument(op: &StageOperation, errors: LabelErrors<'_>) -> super::super::Result<String> {
    op.argument
        .as_ref()
        .ok_or_else(|| super::super::Failure::invalid_harness(errors.missing))?
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| super::super::Failure::invalid_harness(errors.not_string))
}
