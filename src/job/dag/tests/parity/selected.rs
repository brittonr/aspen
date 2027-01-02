//! Selected-sequence schemas, stage signatures, nodes, edges and graph, and the output request,
//! plan, profile, fusion preview and Trellis order of the selected graph.

use super::*;

pub(super) const VALUE_ROWS: &[&str] = &["selected."];
pub(super) const ANALYSIS_ROWS: &[&str] = &[
    "output_request.selected.",
    "plan.selected.",
    "profile.selected.",
    "fusion.selected.",
    "trellis.selected.",
];

const SEQUENCE_OPERATIONS: [&str; 6] = [
    "source-u64",
    "identity-u64",
    "concat-u64",
    "partition-even-u64",
    "drop-u64",
    "sum-u64",
];

fn signature_rows() -> impl Iterator<Item = (String, String)> {
    SEQUENCE_OPERATIONS.into_iter().map(|operation| {
        let signature = stage_signature(operation).expect("selected stage signature");
        row(&format!("selected.signature.{operation}"), signature)
    })
}

#[test]
fn sequence_values_match_base_capture() {
    let value = selected_value();
    let rows = [
        row("selected.sequence_schema", sequence_schema().expect("sequence schema")),
        row("selected.control_schema", control_schema().expect("control schema")),
        row(
            "selected.node.source_123",
            hashed(&selected_node(
                StageNodeIdentity {
                    id: "source",
                    operation: "source-u64",
                },
                &[1, 2, 3],
            )),
        ),
        row(
            "selected.node.ident",
            hashed(&selected_node(
                StageNodeIdentity {
                    id: "ident",
                    operation: "identity-u64",
                },
                &[],
            )),
        ),
        row(
            "selected.node.total",
            hashed(&selected_node(
                StageNodeIdentity {
                    id: "total",
                    operation: "sum-u64",
                },
                &[],
            )),
        ),
        row(
            "selected.edge.data",
            hashed(&selected_edge(SelectedEdgeSpec {
                from_node: "source",
                from_port: "out",
                to_node: "ident",
                to_port: "in",
            })),
        ),
        row(
            "selected.edge.control",
            hashed(&selected_edge(SelectedEdgeSpec {
                from_node: "gate",
                from_port: "done",
                to_node: "source",
                to_port: "after",
            })),
        ),
        row("selected.dag.value", hashed(&value)),
        row("selected.dag.job_ref", selected_dag().job_ref),
    ];
    pin_group(VALUE_ROWS, rows.into_iter().chain(signature_rows()));
}

fn dependency_listing(plan: &TrellisExecutionPlan) -> String {
    let entries = plan
        .kernel
        .dependency_indices
        .iter()
        .map(|(id, deps)| format!("{id}:{}", deps.iter().map(u64::to_string).collect::<Vec<_>>().join("/")))
        .collect::<Vec<_>>();
    listing(&entries)
}

#[test]
fn sequence_analysis_matches_base_capture() {
    let dag = selected_dag();
    let request = default_output_request(&dag).expect("default request");
    let plan = plan_job_dag(&dag, None).expect("plan");
    let profile = profile_job_dag(&dag, None, None).expect("profile");
    let fusion = fusion_preview_job_dag(&dag, None).expect("fusion");
    let chains = fusion.chains.iter().map(|chain| chain.join(">")).collect::<Vec<_>>();
    let trellis = trellis_execution_plan(&dag.nodes, &dag.edges).expect("trellis plan");
    let rows = [
        row("output_request.selected.default.request_ref", request.request_ref),
        row("plan.selected.plan_ref", plan.plan_ref),
        row("plan.selected.receipt", hashed(&plan.receipt_value)),
        row("plan.selected.stage_order", listing(&plan.stage_order)),
        row("profile.selected.profile_ref", profile.profile_ref),
        row("profile.selected.receipt", hashed(&profile.receipt_value)),
        row("fusion.selected.fusion_ref", fusion.fusion_ref),
        row("fusion.selected.receipt", hashed(&fusion.receipt_value)),
        row("fusion.selected.chains", listing(&chains)),
        row("trellis.selected.order_ids", listing(&trellis.kernel.order_ids)),
        row("trellis.selected.dependency_indices", dependency_listing(&trellis)),
    ];
    pin_group(ANALYSIS_ROWS, rows);
}
