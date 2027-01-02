//! Deterministic profiles: stage and edge counts, materialization boundaries, and config-size and
//! cache projections, with no wall-clock measurement.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

struct ProfileCounts {
    cache_entries: u64,
    materialization_boundaries: u64,
    stage_count: u64,
    edge_count: u64,
}

struct StageProfiles {
    config_bytes: u64,
    values: Vec<PackedValue>,
}

fn materialization_boundary_count<V>(dag: &WorkflowTopology<V>) -> Result<u64> {
    let edge_boundaries = dag.edges.iter().filter(|edge| edge.materialization != "stream").count();
    let node_boundaries = dag.nodes.iter().filter(|node| node.kind == "materialize").count();
    count_as_u64(edge_boundaries.saturating_add(node_boundaries), "job profile materialization boundary count")
}

fn profile_counts<V>(dag: &WorkflowTopology<V>, cache_entries: u64) -> Result<ProfileCounts> {
    Ok(ProfileCounts {
        cache_entries,
        materialization_boundaries: materialization_boundary_count(dag)?,
        stage_count: count_as_u64(dag.nodes.len(), "job profile stage count")?,
        edge_count: count_as_u64(dag.edges.len(), "job profile edge count")?,
    })
}

fn cache_projection(kind: &str, cache_entries: u64) -> &'static str {
    if kind == "materialize" {
        return "not-cacheable";
    }
    if cache_entries == 0 {
        "projected-miss"
    } else {
        "candidate-hit-or-miss"
    }
}

struct StageProfileMetrics {
    config_bytes: u64,
    cache_entries: u64,
}

fn stage_profile_value(node: &StageNode, metrics: StageProfileMetrics) -> PackedValue {
    record("job-stage-profile-v1", vec![
        record("id", vec![string(&node.id)]),
        record("kind", vec![string(&node.kind)]),
        record("estimated-config-bytes", vec![u64_value(metrics.config_bytes)]),
        record("cache-projection", vec![string(cache_projection(&node.kind, metrics.cache_entries))]),
        passing_checks(&["deterministic-estimate", "no-wall-clock-time"]),
    ])
}

fn stage_profile_values(dag: &WorkflowTopology, plan: &ExecutionPlan, cache_entries: u64) -> Result<StageProfiles> {
    let mut config_bytes = 0_u64;
    let mut values = Vec::with_capacity(plan.order_ids.len());
    for node_id in &plan.order_ids {
        let node = dag
            .nodes
            .iter()
            .find(|candidate| candidate.id == *node_id)
            .ok_or_else(|| WorkflowError::rejected(format!("job profile missing node {node_id}")))?;
        let encoded_len = molten_preserves_core::writer::encode_canonical(&node.config).len();
        let bytes = count_as_u64(encoded_len, "job profile config bytes")?;
        config_bytes = config_bytes
            .checked_add(bytes)
            .ok_or_else(|| WorkflowError::rejected("job profile estimated config bytes overflowed"))?;
        let value = stage_profile_value(node, StageProfileMetrics {
            config_bytes: bytes,
            cache_entries,
        });
        push_bounded(&mut values, value, MAX_JOB_STAGE_VALUES, "job profile stage values")?;
    }
    debug_assert_eq!(values.len(), plan.order_ids.len());
    debug_assert_eq!(dag.nodes.len(), plan.order_ids.len());
    Ok(StageProfiles { config_bytes, values })
}

fn profile_value<R>(
    input: AnalysisInput<'_, PackedValue, R>,
    stages: StageProfiles,
    counts: &ProfileCounts,
) -> PackedValue {
    record("job-profile-v1", vec![
        string(molten_preserves_core::schema::JOB_PROFILE_SCHEMA),
        record("job", vec![string(&input.dag.job_ref)]),
        record("request", vec![string(&input.request.request_ref)]),
        record("stage-count", vec![u64_value(counts.stage_count)]),
        record("edge-count", vec![u64_value(counts.edge_count)]),
        record("materialization-boundaries", vec![u64_value(counts.materialization_boundaries)]),
        record("estimated-bytes", vec![
            record("config", vec![u64_value(stages.config_bytes)]),
            record("known-cache-entries", vec![u64_value(counts.cache_entries)]),
        ]),
        record("stages", vec![sequence(stages.values)]),
        passing_checks(&[
            "deterministic-profile",
            "no-wall-clock-time",
            "cache-projection-only",
            "trellis-order-bound",
        ]),
    ])
}

/// Profile a parsed graph under an admitted output request, with `cache_entries` known stage
/// cache entries.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn profile_workflow<R>(
    input: AnalysisInput<'_, PackedValue, R>,
    cache_entries: u64,
    oracle: &impl DependencyOracle,
) -> Result<WorkflowProfile> {
    let plan = execution_plan(&input.dag.nodes, &input.dag.edges, oracle)?;
    let counts = profile_counts(input.dag, cache_entries)?;
    let stages = stage_profile_values(input.dag, &plan, counts.cache_entries)?;
    let value = profile_value(input, stages, &counts);
    let profile_ref = canonical_hash(&value);
    debug_assert!(!profile_ref.is_empty());
    debug_assert_eq!(plan.order_ids.len(), input.dag.nodes.len());
    let receipt_value = analysis_receipt_value(AnalysisReceiptValueInput {
        label: "job-profile-receipt-v1",
        schema: molten_preserves_core::schema::JOB_PROFILE_RECEIPT_SCHEMA,
        operation: "profile",
        job_ref: &input.dag.job_ref,
        request_ref: &input.request.request_ref,
        artifact_ref: &profile_ref,
        diagnostics: &[],
        checks: &[
            ("deterministic-profile", "pass"),
            ("no-wall-clock-time", "pass"),
            ("cache-projection-only", "pass"),
        ],
    })?;
    Ok(WorkflowProfile {
        profile_ref,
        job_ref: input.dag.job_ref.clone(),
        request_ref: input.request.request_ref.clone(),
        stage_count: counts.stage_count,
        edge_count: counts.edge_count,
        materialization_boundaries: counts.materialization_boundaries,
        value,
        receipt_value,
    })
}
