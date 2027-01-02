//! Fusion previews: adjacent pure map/filter pairs that could be fused without crossing a
//! materialization, schema, effect, or policy boundary. Previews never rewrite the graph.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn fusion_edge_sort_key<'a>(
    positions: &alloc::collections::BTreeMap<&str, usize>,
    edge: &'a StageEdge,
) -> (bool, usize, &'a String, &'a String) {
    match positions.get(edge.from_node.as_str()) {
        Some(position) => (false, *position, &edge.from_node, &edge.to_node),
        None => (true, 0, &edge.from_node, &edge.to_node),
    }
}

fn is_pure_kind(kind: &str) -> bool {
    matches!(kind, "map" | "filter")
}

/// Whether `node` declares neither effect manifests nor policies, so fusing it crosses no
/// effect or policy boundary.
fn is_boundary_free_node<V>(node: &StageNode<V>) -> bool {
    node.effect_manifest_refs.is_empty() && node.policy_refs.is_empty()
}

fn is_fusion_edge_safe<V>(from: &StageNode<V>, to: &StageNode<V>, edge: &StageEdge) -> bool {
    let is_pure_pair = is_pure_kind(&from.kind) && is_pure_kind(&to.kind);
    let is_plain_stream = edge.schema_ref.is_none() && edge.materialization == "stream";
    let is_boundary_free = is_boundary_free_node(from) && is_boundary_free_node(to);
    is_pure_pair && is_plain_stream && is_boundary_free
}

fn adjacent_chain_value(chain: &[String]) -> PackedValue {
    record("job-fusion-chain-v1", vec![
        record("stages", vec![strings_value(chain)]),
        record("reason", vec![string("pure-adjacent-map-filter")]),
        passing_checks(&[
            "trellis-adjacent-order",
            "no-materialization-boundary",
            "no-effect-policy-boundary",
            "schema-boundary-preserved",
        ]),
    ])
}

fn edge_node<'a, V>(
    node_map: &alloc::collections::BTreeMap<&str, &'a StageNode<V>>,
    node_id: &str,
    direction: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<&'a StageNode<V>> {
    node_map
        .get(node_id)
        .copied()
        .ok_or_else(|| WorkflowError::rejected(format!("fusion edge {} missing node {node_id}", direction.as_str())))
}

/// The fusable adjacent chains of a graph, in plan order, with their records.
fn adjacent_chains<V>(dag: &WorkflowTopology<V>, order_ids: &[String]) -> Result<(Vec<PackedValue>, Vec<Vec<String>>)> {
    let positions = order_ids.iter().enumerate().map(|(index, id)| (id.as_str(), index)).collect();
    let node_map = dag.nodes.iter().map(|node| (node.id.as_str(), node)).collect();
    let mut edges = dag.edges.iter().collect::<Vec<_>>();
    edges.sort_by(|left, right| fusion_edge_sort_key(&positions, left).cmp(&fusion_edge_sort_key(&positions, right)));
    let mut chain_values = Vec::new();
    let mut chains = Vec::new();
    for edge in edges {
        let from = edge_node(&node_map, &edge.from_node, molten_preserves_core::view::FieldLabel("from"))?;
        let to = edge_node(&node_map, &edge.to_node, molten_preserves_core::view::FieldLabel("to"))?;
        if is_fusion_edge_safe(from, to, edge) {
            let chain = vec![from.id.clone(), to.id.clone()];
            push_bounded(&mut chain_values, adjacent_chain_value(&chain), MAX_JOB_EDGES, "job fusion chain values")?;
            push_bounded(&mut chains, chain, MAX_JOB_EDGES, "job fusion chains")?;
        }
    }
    Ok((chain_values, chains))
}

/// Preview the fusable chains of a parsed graph under an admitted output request.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn fusion_preview_workflow<V, R>(
    input: AnalysisInput<'_, V, R>,
    oracle: &impl DependencyOracle,
) -> Result<WorkflowFusionPreview> {
    let AnalysisInput { dag, request } = input;
    let plan = execution_plan(&dag.nodes, &dag.edges, oracle)?;
    let (chain_values, chains) = adjacent_chains(dag, &plan.order_ids)?;
    let value = record("job-fusion-plan-v1", vec![
        string(molten_preserves_core::schema::JOB_FUSION_PLAN_SCHEMA),
        record("job", vec![string(&dag.job_ref)]),
        record("request", vec![string(&request.request_ref)]),
        record("chains", vec![sequence(chain_values)]),
        passing_checks(&[
            "trellis-order-bound",
            "no-reduce-materialize-fusion",
            "effect-policy-boundaries-preserved",
            "fusion-is-preview-only",
        ]),
    ]);
    let fusion_ref = canonical_hash(&value);
    debug_assert!(!fusion_ref.is_empty());
    debug_assert_eq!(plan.order_ids.len(), dag.nodes.len());
    let receipt_value = analysis_receipt_value(AnalysisReceiptValueInput {
        label: "job-fusion-receipt-v1",
        schema: molten_preserves_core::schema::JOB_FUSION_RECEIPT_SCHEMA,
        operation: "fusion-preview",
        job_ref: &dag.job_ref,
        request_ref: &request.request_ref,
        artifact_ref: &fusion_ref,
        diagnostics: &[],
        checks: &[
            ("trellis-order-bound", "pass"),
            ("effect-policy-boundaries-preserved", "pass"),
            ("fusion-preview-only", "pass"),
        ],
    })?;
    Ok(WorkflowFusionPreview {
        fusion_ref,
        job_ref: dag.job_ref.clone(),
        request_ref: request.request_ref.clone(),
        chains,
        value,
        receipt_value,
    })
}
