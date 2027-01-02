//! Local execution plans: the oracle's order, each stage's dependencies, and placement proposals.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn cache_projection(kind: &str) -> &'static str {
    if kind == "materialize" {
        "not-cacheable"
    } else {
        "eligible"
    }
}

fn stage_plan_value<V>(node: &StageNode<V>, plan: &ExecutionPlan) -> Result<PackedValue> {
    let index = *plan
        .node_index
        .get(&node.id)
        .ok_or_else(|| WorkflowError::rejected(format!("job plan missing index for {}", node.id)))?;
    let deps = dependency_ids(plan, &node.id)?;
    Ok(record("job-stage-plan-v1", vec![
        record("id", vec![string(&node.id)]),
        record("trellis-index", vec![u64_value(index)]),
        record("dependencies", vec![strings_value(&deps)]),
        record("placement", vec![string("local")]),
        record("cache-projection", vec![string(cache_projection(&node.kind))]),
        record("policy", vec![refs_sequence(&node.policy_refs)]),
        record("resources", vec![sequence(Vec::new())]),
        passing_checks(&["trellis-dependencies-bound", "placement-is-proposal", "local-only-plan"]),
    ]))
}

/// The `job-stage-plan-v1` record of every stage, in plan order.
pub fn stage_plan_values<V>(dag: &WorkflowTopology<V>, plan: &ExecutionPlan) -> Result<Vec<PackedValue>> {
    let mut node_map = alloc::collections::BTreeMap::new();
    for node in &dag.nodes {
        insert_bounded(&mut node_map, (node.id.as_str(), node), MAX_JOB_NODES, "job plan node map")?;
    }
    let mut stage_values = Vec::with_capacity(plan.order_ids.len());
    for node_id in &plan.order_ids {
        let node = node_map
            .get(node_id.as_str())
            .ok_or_else(|| WorkflowError::rejected(format!("job plan missing node {node_id}")))?;
        push_bounded(&mut stage_values, stage_plan_value(node, plan)?, MAX_JOB_STAGE_VALUES, "job plan stage values")?;
    }
    Ok(stage_values)
}

/// Plan a parsed graph under an admitted output request.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn plan_workflow<V, R>(input: AnalysisInput<'_, V, R>, oracle: &impl DependencyOracle) -> Result<WorkflowPlan> {
    let AnalysisInput { dag, request } = input;
    let plan = execution_plan(&dag.nodes, &dag.edges, oracle)?;
    let stage_values = stage_plan_values(dag, &plan)?;
    let value = record("job-plan-v1", vec![
        string(molten_preserves_core::schema::JOB_PLAN_SCHEMA),
        record("job", vec![string(&dag.job_ref)]),
        record("request", vec![string(&request.request_ref)]),
        record("stage-order", vec![strings_value(&plan.order_ids)]),
        record("stages", vec![sequence(stage_values)]),
        record("policy", vec![refs_sequence(&combined_policy_refs::<V, V>(
            dag,
            &request.policy_refs,
            None,
        ))]),
        passing_checks(&[
            "trellis-topo-order",
            "trellis-deps-ready",
            "canonical-node-index-map",
            "placement-proposals-only",
        ]),
    ]);
    let plan_ref = canonical_hash(&value);
    debug_assert!(!plan_ref.is_empty());
    debug_assert_eq!(plan.order_ids.len(), dag.nodes.len());
    let receipt_value = analysis_receipt_value(AnalysisReceiptValueInput {
        label: "job-plan-receipt-v1",
        schema: molten_preserves_core::schema::JOB_PLAN_RECEIPT_SCHEMA,
        operation: "plan",
        job_ref: &dag.job_ref,
        request_ref: &request.request_ref,
        artifact_ref: &plan_ref,
        diagnostics: &[],
        checks: &[
            ("trellis-topo-order", "pass"),
            ("trellis-deps-ready", "pass"),
            ("canonical-plan-ref", "pass"),
        ],
    })?;
    Ok(WorkflowPlan {
        plan_ref,
        job_ref: dag.job_ref.clone(),
        request_ref: request.request_ref.clone(),
        stage_order: plan.order_ids,
        value,
        receipt_value,
    })
}
