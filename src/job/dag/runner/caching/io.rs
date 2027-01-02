fn parse_cached_stage_output(
    value: &super::super::super::IoValue,
) -> super::super::super::Result<Vec<super::super::super::IoValue>> {
    let Some(items) = value.collect_sequence() else {
        return Err(super::super::super::Failure::invalid_harness("cached job stage output must be a sequence"));
    };
    let label = "cached job stage output";
    super::super::super::bridge::fields::ensure_count_at_most(
        items.len(),
        super::super::super::bridge::fields::CountLimit(super::super::super::bridge::fields::MAX_JOB_STAGE_VALUES),
        label,
    )?;
    let mut values = Vec::with_capacity(items.len());
    for item in items.iter() {
        super::super::super::bridge::fields::push_bounded(
            &mut values,
            crate::codec::value_to_iovalue(item),
            super::super::super::bridge::fields::MAX_JOB_STAGE_VALUES,
            label,
        )?;
    }
    debug_assert_eq!(values.len(), items.len());
    debug_assert!(values.len() <= super::super::super::bridge::fields::MAX_JOB_STAGE_VALUES);
    Ok(values)
}

pub(super) fn stage_memo_hit(
    input: &super::StageMemo<'_>,
) -> super::super::super::Result<Option<super::super::super::JobStageRun>> {
    let policy_refs =
        super::super::super::facade::topology::combined_policy_refs(input.dag, input.request, Some(input.node));
    let lookup = crate::memo::GetInput {
        current_policy_refs: policy_refs.clone(),
        current_handler_profile_ref: input.request.handler_profile_ref.clone(),
        current_capability_refs: Vec::new(),
        current_revocation_refs: Vec::new(),
        semantic: true,
        ..crate::memo::GetInput::default()
    };
    let Ok(hit) = crate::memo::get(input.cache_root, input.key_ref, &lookup) else {
        return Ok(None);
    };
    let Some(output) = hit.output else {
        return Ok(None);
    };
    let output_values = parse_cached_stage_output(&output)?;
    if input.dag.version == super::super::super::SELECTED_SEQUENCE_PROFILE {
        super::super::super::steer::validate_selected_outputs(input.node, &output_values)?;
    }
    let output_refs = super::refs_for_values(&output_values)?;
    let cache_ref = crate::codec::canonical_hash(&hit.receipt_value)?;
    debug_assert_eq!(output_refs.len(), output_values.len());
    debug_assert!(!cache_ref.is_empty());
    let receipt_value = super::super::super::facade::outcomes::job_receipt_value(
        molten_job_dag_core::outcomes::WorkflowReceiptInput {
            operation: "memo-hit",
            decision: "pass",
            job_ref: Some(&input.dag.job_ref),
            request_ref: Some(&input.request.request_ref),
            stage_id: Some(&input.node.id),
            input_refs: &super::refs_for_values(input.inputs)?,
            output_refs: &output_refs,
            cache_ref: Some(&cache_ref),
            effect_refs: &[],
            policy_refs: &policy_refs,
            evidence_refs: std::slice::from_ref(&cache_ref),
            diagnostics: &[],
            checks: &[
                ("eval-cache-hit", "pass"),
                ("memo-key-bound", "pass"),
                ("policy-current-revalidation", "pass"),
            ],
        },
    )?;
    let node_id = input.node.id.clone();
    Ok(Some(super::super::super::JobStageRun {
        node_id,
        output_values,
        output_refs,
        receipt_value,
    }))
}

pub(super) fn stage_memo_store(
    input: &super::StageMemo<'_>,
    stage: super::super::super::JobStageRun,
) -> super::super::super::Result<super::super::super::JobStageRun> {
    let stage_output = crate::codec::sequence(stage.output_values.clone());
    let policy_refs =
        super::super::super::facade::topology::combined_policy_refs(input.dag, input.request, Some(input.node));
    let tier = if policy_refs.is_empty() {
        crate::memo::TIER_PURE
    } else {
        crate::memo::TIER_POLICY_CURRENT
    };
    let stage_receipt_ref = crate::codec::canonical_hash(&stage.receipt_value)?;
    let cache_put = crate::memo::put(input.cache_root, input.key_input, &crate::memo::ValueInput {
        tier: tier.to_string(),
        status: crate::memo::STATUS_PASS.to_string(),
        output: Some(stage_output),
        dependency_refs: input.key_input.dependency_refs.clone(),
        policy_refs: policy_refs.clone(),
        evidence_refs: vec![stage_receipt_ref.clone()],
        diagnostics: Vec::new(),
    })?;
    let cache_ref = crate::codec::canonical_hash(&cache_put.receipt_value)?;
    debug_assert!(!stage_receipt_ref.is_empty());
    debug_assert!(!cache_ref.is_empty());
    let evidence_refs = vec![stage_receipt_ref, cache_ref.clone()];
    let receipt_value = super::super::super::facade::outcomes::job_receipt_value(
        molten_job_dag_core::outcomes::WorkflowReceiptInput {
            operation: "stage",
            decision: "pass",
            job_ref: Some(&input.dag.job_ref),
            request_ref: Some(&input.request.request_ref),
            stage_id: Some(&input.node.id),
            input_refs: &super::refs_for_values(input.inputs)?,
            output_refs: &stage.output_refs,
            cache_ref: Some(&cache_ref),
            effect_refs: &[],
            policy_refs: &policy_refs,
            evidence_refs: &evidence_refs,
            diagnostics: &[],
            checks: &[
                ("eval-cache-miss", "pass"),
                ("stage-executed", "pass"),
                ("memo-key-bound", "pass"),
            ],
        },
    )?;
    Ok(super::super::super::JobStageRun { receipt_value, ..stage })
}
