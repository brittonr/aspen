//! Finishing a run: the requested roots' final outputs, their refs, and the run receipt over the
//! stage receipts.

/// The executed stages of a run, ready to be finished.
pub(in super::super) struct CompleteInput<'a> {
    pub(in super::super) dag: &'a super::super::JobDag,
    pub(in super::super) request: &'a super::super::JobOutputRequest,
    pub(in super::super) plan: &'a super::super::facade::topology::TrellisExecutionPlan,
    pub(in super::super) outputs_by_index: &'a [Option<Vec<super::super::IoValue>>],
    pub(in super::super) output_refs_by_index: &'a [Option<Vec<String>>],
    pub(in super::super) stage_receipt_refs: &'a [String],
}

/// A finished run's final output refs, output sequence, and run receipt.
pub(in super::super) struct RunFinish {
    pub(in super::super) output_refs: Vec<String>,
    pub(in super::super) output_value: super::super::IoValue,
    pub(in super::super) receipt_value: super::super::IoValue,
}

struct FinalRunOutputs {
    refs: Vec<String>,
    value: super::super::IoValue,
}

pub(in super::super) fn complete_run(input: CompleteInput<'_>) -> super::super::Result<RunFinish> {
    let roots = super::super::inspect::framing::requested_output_roots(input.dag, input.request)?;
    let final_outputs = collect_final_run_outputs(&input, roots)?;
    let evidence_refs = collect_run_evidence_refs(input.dag, input.stage_receipt_refs)?;
    let receipt_value = run_finish_receipt_value(&input, &final_outputs.refs, &evidence_refs)?;
    Ok(RunFinish {
        output_refs: final_outputs.refs,
        output_value: final_outputs.value,
        receipt_value,
    })
}

fn collect_final_run_outputs(input: &CompleteInput<'_>, roots: Vec<String>) -> super::super::Result<FinalRunOutputs> {
    let mut final_values = Vec::with_capacity(roots.len());
    let mut final_refs = Vec::with_capacity(roots.len());
    let mut selected_value_count = 0usize;
    for root in roots {
        let root_index = output_root_index(input.plan, &root)?;
        let values = output_values_for_root(input.outputs_by_index, root_index, &root)?;
        super::super::steer::count_selected_final_values(input.dag, values, &mut selected_value_count)?;
        super::super::bridge::fields::extend_cloned_bounded(
            &mut final_values,
            values,
            super::super::bridge::fields::MAX_JOB_STAGE_VALUES,
            "job final values",
        )?;
        if let Some(refs) = input.output_refs_by_index.get(root_index).and_then(Option::as_ref) {
            super::super::bridge::fields::extend_cloned_bounded(
                &mut final_refs,
                refs,
                super::super::bridge::fields::MAX_JOB_REFS,
                "job final refs",
            )?;
        }
    }
    let value = crate::codec::sequence(final_values);
    let refs = ensure_final_output_ref(final_refs, &value)?;
    debug_assert!(!refs.is_empty());
    debug_assert!(refs.len() <= super::super::bridge::fields::MAX_JOB_REFS);
    Ok(FinalRunOutputs { refs, value })
}

fn output_root_index(
    plan: &super::super::facade::topology::TrellisExecutionPlan,
    root: &str,
) -> super::super::Result<usize> {
    plan.node_index.get(root).copied().ok_or_else(|| {
        super::super::Failure::invalid_harness(format!("job output root {root} missing from node index"))
    })
}

fn output_values_for_root<'a>(
    outputs_by_index: &'a [Option<Vec<super::super::IoValue>>],
    root_index: usize,
    root: &str,
) -> super::super::Result<&'a [super::super::IoValue]> {
    outputs_by_index
        .get(root_index)
        .and_then(Option::as_deref)
        .ok_or_else(|| super::super::Failure::invalid_harness(format!("job output root {root} was not executed")))
}

fn ensure_final_output_ref(
    mut final_refs: Vec<String>,
    output_value: &super::super::IoValue,
) -> super::super::Result<Vec<String>> {
    if final_refs.is_empty() {
        super::super::bridge::fields::push_bounded(
            &mut final_refs,
            crate::codec::canonical_hash(output_value)?,
            super::super::bridge::fields::MAX_JOB_REFS,
            "job final refs",
        )?;
    }
    Ok(final_refs)
}

fn collect_run_evidence_refs(
    dag: &super::super::JobDag,
    stage_receipt_refs: &[String],
) -> super::super::Result<Vec<String>> {
    let label = "job receipt evidence refs";
    let maximum = super::super::bridge::fields::MAX_JOB_REFS;
    let evidence_count = super::super::bridge::fields::checked_count_sum(
        super::super::bridge::fields::CountAddends {
            left: dag.evidence_refs.len(),
            right: stage_receipt_refs.len(),
        },
        super::super::bridge::fields::CountLimit(maximum),
        label,
    )?;
    let mut evidence_refs = Vec::with_capacity(evidence_count);
    super::super::bridge::fields::extend_cloned_bounded(&mut evidence_refs, &dag.evidence_refs, maximum, label)?;
    super::super::bridge::fields::extend_cloned_bounded(&mut evidence_refs, stage_receipt_refs, maximum, label)?;
    Ok(evidence_refs)
}

fn run_finish_receipt_value(
    input: &CompleteInput<'_>,
    final_refs: &[String],
    evidence_refs: &[String],
) -> super::super::Result<super::super::IoValue> {
    super::super::facade::outcomes::job_receipt_value(molten_job_dag_core::outcomes::WorkflowReceiptInput {
        operation: "run",
        decision: "pass",
        job_ref: Some(&input.dag.job_ref),
        request_ref: Some(&input.request.request_ref),
        stage_id: None,
        input_refs: input.stage_receipt_refs,
        output_refs: final_refs,
        cache_ref: None,
        effect_refs: &[],
        policy_refs: &super::super::facade::topology::combined_policy_refs(input.dag, input.request, None),
        evidence_refs,
        diagnostics: &[],
        checks: &[
            ("deterministic-topological-order", "pass"),
            ("trellis-topo-order", "pass"),
            ("trellis-deps-ready", "pass"),
            ("stage-receipts-bound", "pass"),
            ("output-refs-bound", "pass"),
        ],
    })
}
