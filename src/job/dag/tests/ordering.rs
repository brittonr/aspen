//! Job DAG state-machine proofs: deterministic Trellis order, fail-closed topology, the dependency
//! readiness gate, and the capability-scoped source runner.

use super::*;

const GENERATED_JOB_MIN_NODES: u64 = 2;
const GENERATED_JOB_MAX_NODES: u64 = 5;
const JOB_OUT_OF_RANGE_DEPENDENCY_INDEX: u64 = 99;

fn generated_node_id(index: usize) -> String {
    format!("n{index}")
}

fn generated_map_node(id: &str) -> IoValue {
    test_node_value(
        TestNodeHeader { id, kind: "map" },
        &["in".to_string()],
        &["out".to_string()],
        crate::codec::record("op", vec![crate::codec::string("identity")]),
    )
    .expect("generated map node")
}

fn generated_chain_dag(node_count: usize) -> JobDag {
    let mut nodes = Vec::with_capacity(node_count);
    let mut edges = Vec::with_capacity(node_count.saturating_sub(1));
    for index in 0..node_count {
        nodes.push(generated_map_node(&generated_node_id(index)));
        if index > 0 {
            let from_node = generated_node_id(index.saturating_sub(1));
            let to_node = generated_node_id(index);
            edges.push(
                stream_edge_value(StreamEdge {
                    from_node: &from_node,
                    to_node: &to_node,
                })
                .expect("generated edge"),
            );
        }
    }
    let output_roots = vec![generated_node_id(node_count.saturating_sub(1))];
    debug_assert_eq!(nodes.len(), node_count);
    debug_assert_eq!(edges.len(), node_count.saturating_sub(1));
    let value = test_dag_value(nodes, edges, &output_roots).expect("generated dag");
    parse_job_dag_value(&value).expect("generated dag parses")
}

fn assert_plan_edges_are_ordered(dag: &JobDag, plan: &TrellisExecutionPlan) {
    let positions = plan
        .kernel
        .order_ids
        .iter()
        .enumerate()
        .map(|(index, node_id)| (node_id.clone(), index))
        .collect::<OrderedMap<_, _>>();
    for edge in &dag.edges {
        let from_position = positions.get(&edge.from_node).expect("from position");
        let to_position = positions.get(&edge.to_node).expect("to position");
        assert!(from_position < to_position);
        let from_index = usize_to_u64(*plan.node_index.get(&edge.from_node).expect("from index"), "from index")
            .expect("from index u64");
        assert!(plan.kernel.dependency_indices.get(&edge.to_node).expect("to deps").contains(&from_index));
    }
}

#[hegel::test(test_cases = 12)]
fn hegel_job_dag_generated_topological_order_is_deterministic(tc: hegel::TestCase) {
    // r[verify molten.job_dag_state_machine_proof.topological_order_determinism]
    let node_count = usize::try_from(
        tc.draw(
            hegel::generators::integers::<u64>()
                .min_value(GENERATED_JOB_MIN_NODES)
                .max_value(GENERATED_JOB_MAX_NODES),
        ),
    )
    .expect("node count");
    let dag = generated_chain_dag(node_count);
    let first = trellis_execution_plan(&dag.nodes, &dag.edges).expect("first plan");
    let second = trellis_execution_plan(&dag.nodes, &dag.edges).expect("second plan");
    assert_eq!(first.kernel.order_ids, second.kernel.order_ids);
    assert_eq!(first.node_index, second.node_index);
    assert_eq!(first.kernel.dependency_indices, second.kernel.dependency_indices);
    assert_plan_edges_are_ordered(&dag, &first);
}

#[test]
fn job_dag_topology_negative_cases_fail_closed() {
    // r[verify molten.job_dag_state_machine_proof.topological_order_determinism]
    let a = generated_map_node("a");
    let duplicate_a = generated_map_node("a");
    let duplicate =
        test_dag_value(vec![a.clone(), duplicate_a], Vec::new(), &["a".to_string()]).expect("duplicate dag value");
    assert!(parse_job_dag_value(&duplicate).expect_err("duplicate denied").to_string().contains("duplicate"));

    let unknown_edge = stream_edge_value(StreamEdge {
        from_node: "a",
        to_node: "missing",
    })
    .expect("unknown edge");
    let unknown = test_dag_value(vec![a.clone()], vec![unknown_edge], &["a".to_string()]).expect("unknown dag value");
    assert!(parse_job_dag_value(&unknown).expect_err("unknown denied").to_string().contains("unknown"));

    let b = generated_map_node("b");
    let ab = stream_edge_value(StreamEdge {
        from_node: "a",
        to_node: "b",
    })
    .expect("ab");
    let ba = stream_edge_value(StreamEdge {
        from_node: "b",
        to_node: "a",
    })
    .expect("ba");
    let cyclic = test_dag_value(vec![a.clone(), b], vec![ab, ba], &["b".to_string()]).expect("cycle dag value");
    assert!(parse_job_dag_value(&cyclic).expect_err("cycle denied").to_string().contains("trellis"));

    let node = parse_job_node_value(&a).expect("parse node");
    let mut plan = trellis_execution_plan(std::slice::from_ref(&node), &[]).expect("single-node plan");
    plan.kernel.dependency_indices.insert(node.id.clone(), vec![JOB_OUT_OF_RANGE_DEPENDENCY_INDEX]);
    assert!(
        molten_job_dag_core::ordering::dependency_ids(&plan.kernel, &node.id)
            .map_err(crate::workload::tree::bridge::convert::denied)
            .expect_err("out-of-range dependency denied")
            .to_string()
            .contains("has no node")
    );
}

#[test]
fn job_dag_dependency_readiness_gate_denies_unsatisfied_and_missing_inputs() {
    // r[verify molten.job_dag_state_machine_proof.dependency_readiness_gate]
    let dag = generated_chain_dag(usize::try_from(GENERATED_JOB_MIN_NODES).expect("generated node count fits usize"));
    let plan = trellis_execution_plan(&dag.nodes, &dag.edges).expect("plan");
    let dependent = generated_node_id(usize::try_from(GENERATED_JOB_MIN_NODES - 1).expect("dependent index"));
    let deps = plan.kernel.dependency_indices.get(&dependent).expect("dependent deps");
    assert!(!trellis::job_dag::all_deps_satisfied(deps, &[]));
    assert_ne!(trellis::job_dag::unsatisfied_count(deps, &[]), 0);
    let dependency_index = *deps.first().expect("dependency index");
    assert!(trellis::job_dag::all_deps_satisfied(deps, &[dependency_index]));
    assert_eq!(trellis::job_dag::unsatisfied_count(deps, &[dependency_index]), 0);

    let node = find_job_node(&dag.nodes, &dependent).expect("dependent node");
    let missing_outputs = vec![None; dag.nodes.len()];
    assert!(
        gather_inputs(node, &dag.edges, &missing_outputs, &plan)
            .expect_err("missing output slot denied")
            .to_string()
            .contains("not available")
    );

    let root = temp_dir("job-missing-executable-proof");
    let registry = root.join("registry");
    let missing_stage = generated_map_node("missing-stage");
    let dag_value = test_dag_value(vec![missing_stage], Vec::new(), &["missing-stage".to_string()])
        .expect("missing executable dag");
    let installed = install_job_dag(&registry, &dag_value).expect("install missing executable dag");
    assert_eq!(installed.decision, JOB_DECISION_PASS);
    let sync_ref = test_ref("missing-executable-sync");
    let policy_refs = vec![test_ref("missing-executable-policy")];
    let capability_refs = vec![test_ref("missing-executable-capability")];
    let evidence_refs = vec![sync_ref.clone(), test_ref("missing-executable-source-gate")];
    let resource_refs = vec![test_ref("missing-executable-resource")];
    let admission_request = job_admission_request_value(AdmissionRequestValueInput {
        job_ref: &installed.job_ref,
        sync_ref: &sync_ref,
        stage_ids: &[],
        target_peer: "peer:missing-executable",
        policy_refs: &policy_refs,
        capability_refs: &capability_refs,
        evidence_refs: &evidence_refs,
        resource_refs: &resource_refs,
    })
    .expect("admission request");
    let admission = admission_plan_value(&registry, &admission_request).expect("admission plan");
    assert_eq!(admission.decision, JOB_DECISION_DENY);
    assert!(
        admission
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.contains("lacks artifact-backed executable operation")),
        "missing executable diagnostics: {:?}",
        admission.diagnostics
    );
}

#[test]
fn capability_node_runner_fails_closed_for_typed_storage_without_losing_chunk_authority() {
    let workspace = crate::test_support::Workspace::new("job-capability-typed-storage-deny").expect("test workspace");
    let state = workspace.state().expect("state root");
    let root = crate::node_state::DirectoryRoot::from_dir(state.dir().try_clone().expect("clone state root"));
    root.create_layout().expect("node layout");
    let chunk_root = root.chunk_store().expect("chunk root");
    let options = CapabilityJobRunOptions {
        chunk_root: &chunk_root,
    };
    let node = JobNode {
        id: "source".to_string(),
        kind: "source".to_string(),
        stage_artifact_ref: None,
        input_ports: Vec::new(),
        output_ports: vec!["out".to_string()],
        config: crate::codec::record("source", vec![crate::codec::record("typed-storage", vec![
            crate::codec::string("namespace"),
            crate::codec::string("key"),
            crate::codec::record("none", Vec::new()),
        ])]),
        effect_manifest_refs: Vec::new(),
        policy_refs: Vec::new(),
        evidence_refs: Vec::new(),
        checks: Vec::new(),
    };
    let mut effects = Vec::new();
    let error = crate::workload::tree::runner::ingest::execute_source_with_capabilities(&node, &options, &mut effects)
        .expect_err("typed storage must fail closed without a capability adapter");
    assert!(error.to_string().contains("capability-aware typed storage adapter"));
    assert!(effects.is_empty());

    let put = crate::blocks::put_bytes_with_root(
        &chunk_root,
        "job-capability-test",
        b"still-authorized",
        crate::blocks::DEFAULT_FIXED_V1_CHUNK_SIZE,
    )
    .expect("chunk authority remains usable");
    crate::blocks::read_object_with_root(&chunk_root, &put.manifest_ref).expect("read capability chunk");
}
