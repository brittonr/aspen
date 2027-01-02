use molten::world_operator::*;
use molten_core::world_operator::*;

pub(super) fn write_plan(
    run: &WorkflowRun,
    plan_out: &std::path::Path,
    receipt_out: Option<&std::path::Path>,
    summary_out: Option<&std::path::Path>,
) -> molten::failures::Result<()> {
    std::fs::write(plan_out, &run.plan_record.bytes)?;
    if let Some(receipt_out) = receipt_out {
        std::fs::write(receipt_out, &run.receipt_record.bytes)?;
    }
    if let Some(summary_out) = summary_out {
        std::fs::write(summary_out, &run.summary_record.bytes)?;
    }
    println!("{}", run.rendered_summary);
    println!("plan_out={}", plan_out.display());
    println!("mutation_executed=false");
    Ok(())
}

pub(super) fn write_apply_denial(
    run: &WorkflowRun,
    submitted_plan_ref: &str,
    receipt_out: &std::path::Path,
) -> molten::failures::Result<()> {
    let operation = run
        .plan
        .operations
        .first()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("world mutation plan has no operation"))?;
    let blocker = OpsWorkflowBlocker {
        operation_id: operation.operation_id.clone(),
        code: if submitted_plan_ref == run.plan.plan_ref {
            OpsWorkflowBlockerCode::HandlerUnavailable
        } else {
            OpsWorkflowBlockerCode::StalePlan
        },
        evidence_ref: canonical_ref(submitted_plan_ref),
    };
    let receipt = build_ops_workflow_voucher(&run.plan, Vec::new(), Some(blocker)).map_err(|issues| {
        molten::failures::Failure::invalid_harness(format!("world mutation denial receipt failed: {issues:?}"))
    })?;
    let canonical = canonical_workflow_receipt(&receipt)?;
    debug_assert!(!receipt.receipt_ref.is_empty(), "denial receipt_ref must be non-empty");
    debug_assert!(!canonical.bytes.is_empty(), "canonical denial receipt bytes must be non-empty");
    std::fs::write(receipt_out, &canonical.bytes)?;
    println!("receipt_ref={}", receipt.receipt_ref);
    println!("receipt_out={}", receipt_out.display());
    println!("decision=denied");
    println!("mutation_executed=false");
    Err(molten::failures::Failure::invalid_harness(
        "world mutation requires an admitted component handler and fresh current-facts adapter",
    ))
}

fn canonical_ref(value: &str) -> Option<String> {
    molten::codec::validate_content_ref(value).ok().map(|()| value.to_string())
}
