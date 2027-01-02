//! Nodes, edges, graphs, output requests, and plan/profile/fusion/order analysis of the v1 graphs;
//! sync, admission and execution requests, content refs, the blob-ref submission, builtin stage
//! operations, and local refs.

use super::*;

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn nodes_edges_and_dags_match_base() {
    let nodes = nodes();
    pin(molten_preserves_core::view::FieldLabel("node.source"), &canonical_hash(&nodes.source));
    pin(molten_preserves_core::view::FieldLabel("node.map_wrap"), &canonical_hash(&nodes.map));
    pin(molten_preserves_core::view::FieldLabel("node.filter_match_record"), &canonical_hash(&nodes.filter));
    pin(molten_preserves_core::view::FieldLabel("node.reduce_sum_u64"), &canonical_hash(&nodes.reduce));
    pin(
        molten_preserves_core::view::FieldLabel("node.materialize_inline"),
        &canonical_hash(&nodes.materialize),
    );
    let identity_ref = builtin_stage_operation_ref("identity").expect("identity ref");
    let annotated = stage_node_value(
        NodeValueInput {
            id: "annotated",
            kind: "map",
            stage_artifact_ref: Some(&identity_ref),
            input_ports: &ids(&["in"]),
            output_ports: &ids(&["out"]),
            config: op("identity"),
            effect_manifest_refs: &[r("parity-node-effect")],
            policy_refs: &[r("parity-node-policy")],
            evidence_refs: &[r("parity-node-evidence")],
        },
        &CanonicalOrder,
    )
    .expect("annotated node");
    pin(molten_preserves_core::view::FieldLabel("node.annotated_identity"), &canonical_hash(&annotated));
    pin(
        molten_preserves_core::view::FieldLabel("edge.stream"),
        &canonical_hash(&stream(super::fixtures::EdgeEndpoints {
            from_node: "source",
            to_node: "map",
        })),
    );
    let edge = |from_node, to_node, schema_ref, partitioning, materialization| {
        stage_edge_value(EdgeValueInput {
            from_node,
            from_port: "out",
            to_node,
            to_port: "in",
            schema_ref,
            partitioning,
            materialization,
        })
        .expect("edge value")
    };
    let schema = r("parity-edge-schema");
    let typed = edge("map", "filter", Some(schema.as_str()), "partitioned", "typed-ref");
    pin(molten_preserves_core::view::FieldLabel("edge.typed_ref_partitioned"), &canonical_hash(&typed));
    pin(
        molten_preserves_core::view::FieldLabel("edge.content_ref_single"),
        &canonical_hash(&edge("filter", "out", None, "single", "content-ref")),
    );
    let v1 = workflow_v1_value(&nodes);
    pin(molten_preserves_core::view::FieldLabel("dag.v1.value"), &canonical_hash(&v1));
    pin(molten_preserves_core::view::FieldLabel("dag.v1.job_ref"), &parsed(&v1).job_ref);
    let sum = workflow_sum_value(&nodes);
    pin(molten_preserves_core::view::FieldLabel("dag.sum.value"), &canonical_hash(&sum));
    pin(molten_preserves_core::view::FieldLabel("dag.sum.job_ref"), &parsed(&sum).job_ref);
}

fn explicit_request_value(dag: &WorkflowTopology) -> Packed {
    output_request_value(OutputRequestValueInput {
        dag_ref: &dag.job_ref,
        roots: &ids(&["out"]),
        materialization: "inline",
        policy_refs: &[r("parity-request-policy")],
        handler_profile_ref: Some(&r("parity-handler-profile")),
        seed_config_ref: Some(&r("parity-seed-config")),
    })
    .expect("explicit output request")
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn output_requests_match_base() {
    let nodes = nodes();
    let dag = parsed(&workflow_v1_value(&nodes));
    let sum = parsed(&workflow_sum_value(&nodes));
    pin(
        molten_preserves_core::view::FieldLabel("output_request.v1.explicit"),
        &canonical_hash(&explicit_request_value(&dag)),
    );
    let v1_default = default_output_request(&dag).expect("v1 default request");
    pin(
        molten_preserves_core::view::FieldLabel("output_request.v1.default.request_ref"),
        &v1_default.request_ref,
    );
    let sum_default = default_output_request(&sum).expect("sum default request");
    pin(
        molten_preserves_core::view::FieldLabel("output_request.sum.default.request_ref"),
        &sum_default.request_ref,
    );
}

fn listed(values: &[String]) -> String {
    format!("[{}]", values.join(","))
}

fn dependency_listing(plan: &ExecutionPlan) -> String {
    let entries = plan
        .dependency_indices
        .iter()
        .map(|(id, deps)| format!("{id}:{}", deps.iter().map(u64::to_string).collect::<Vec<_>>().join("/")))
        .collect::<Vec<_>>();
    listed(&entries)
}

fn pin_analysis(label: &str, dag: &WorkflowTopology, request: &OutputRequest) {
    let row = |name: String, actual: &str| pin(molten_preserves_core::view::FieldLabel(&name), actual);
    let input = AnalysisInput { dag, request };
    let plan = plan_workflow(input, &KahnOracle).expect("plan");
    row(format!("plan.{label}.plan_ref"), &plan.plan_ref);
    row(format!("plan.{label}.receipt"), &canonical_hash(&plan.receipt_value));
    row(format!("plan.{label}.stage_order"), &listed(&plan.stage_order));
    let profile = profile_workflow(input, 0, &KahnOracle).expect("profile");
    row(format!("profile.{label}.profile_ref"), &profile.profile_ref);
    row(format!("profile.{label}.receipt"), &canonical_hash(&profile.receipt_value));
    let fusion = fusion_preview_workflow(input, &KahnOracle).expect("fusion preview");
    row(format!("fusion.{label}.fusion_ref"), &fusion.fusion_ref);
    row(format!("fusion.{label}.receipt"), &canonical_hash(&fusion.receipt_value));
    let chains = fusion.chains.iter().map(|chain| chain.join(">")).collect::<Vec<_>>();
    row(format!("fusion.{label}.chains"), &listed(&chains));
    let order = execution_plan(&dag.nodes, &dag.edges, &KahnOracle).expect("execution plan");
    row(format!("trellis.{label}.order_ids"), &listed(&order.order_ids));
    row(format!("trellis.{label}.dependency_indices"), &dependency_listing(&order));
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn plans_profiles_fusion_and_order_match_base() {
    let nodes = nodes();
    let dag = parsed(&workflow_v1_value(&nodes));
    let sum = parsed(&workflow_sum_value(&nodes));
    pin_analysis("v1", &dag, &default_output_request(&dag).expect("v1 default request"));
    pin_analysis("sum", &sum, &default_output_request(&sum).expect("sum default request"));
    let explicit = parse_output_request_value(&explicit_request_value(&dag), &dag.job_ref).expect("explicit");
    let plan = plan_workflow(
        AnalysisInput {
            dag: &dag,
            request: &explicit,
        },
        &KahnOracle,
    )
    .expect("explicit plan");
    pin(molten_preserves_core::view::FieldLabel("plan.v1.explicit_request.plan_ref"), &plan.plan_ref);
    pin(
        molten_preserves_core::view::FieldLabel("plan.v1.explicit_request.receipt"),
        &canonical_hash(&plan.receipt_value),
    );
}

const BUILTIN_OPERATIONS: [&str; 14] = [
    "source",
    "materialize",
    "identity",
    "wrap",
    "tag-record",
    "project-field",
    "keep-all",
    "drop-all",
    "equals",
    "match-record",
    "count",
    "sum-u64",
    "sum-integers",
    "concat-lists",
];

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn requests_match_base() {
    let flow = flow();
    pin(molten_preserves_core::view::FieldLabel("sync_request.value"), &canonical_hash(&flow.sync_value));
    let sync = parse_sync_request_value(&flow.sync_value).expect("sync request");
    pin(molten_preserves_core::view::FieldLabel("sync_request.request_ref"), &sync.request_ref);
    pin(
        molten_preserves_core::view::FieldLabel("admission_request.request_ref"),
        &flow.admission_request.request_ref,
    );
    pin(
        molten_preserves_core::view::FieldLabel("execution_request.request_ref"),
        &flow.execution.request_ref,
    );
    pin(
        molten_preserves_core::view::FieldLabel("execution_request.value"),
        &canonical_hash(&flow.execution_value),
    );
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn content_refs_and_submission_match_base() {
    let executable_value = content_ref_value(&executable()).expect("executable content ref");
    pin(
        molten_preserves_core::view::FieldLabel("content_ref.executable"),
        &canonical_hash(&executable_value),
    );
    let input_value = content_ref_value(&input_content()).expect("input content ref");
    pin(
        molten_preserves_core::view::FieldLabel("content_ref.input_with_schema"),
        &canonical_hash(&input_value),
    );
    let (value, parsed) = submission();
    pin(molten_preserves_core::view::FieldLabel("ref_submission.value"), &canonical_hash(&value));
    pin(molten_preserves_core::view::FieldLabel("ref_submission.submission_ref"), &parsed.submission_ref);
}

#[test]
// r[verify molten.job_dag.no_std_job_dag_kernel]
pub(super) fn builtin_operations_and_local_refs_match_base() {
    for operation in BUILTIN_OPERATIONS {
        let reference = builtin_stage_operation_ref(operation).expect("builtin operation ref");
        pin(molten_preserves_core::view::FieldLabel(&format!("builtin_op.{operation}")), &reference);
    }
    pin(
        molten_preserves_core::view::FieldLabel("local_ref.parity"),
        &local_ref("parity-kind", molten_preserves_core::view::FieldLabel("parity-label")),
    );
}
