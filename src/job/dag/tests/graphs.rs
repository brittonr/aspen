//! Graph identity, local runs, Trellis ordering, ambient-token denial, and planning previews.

use super::*;

#[test]
fn dag_identity_is_stable_and_ignores_names() {
    let dag = fixture_value("identity");
    let parsed = parse_job_dag_value(&dag).expect("parse dag");
    let reparsed = parse_job_dag_value(
        &crate::codec::parse_text(&crate::codec::to_text(&dag).expect("text")).expect("text parse"),
    )
    .expect("reparse");
    assert_eq!(parsed.job_ref, reparsed.job_ref);
    let changed = fixture_value("count");
    let changed = parse_job_dag_value(&changed).expect("changed parse");
    assert_ne!(parsed.job_ref, changed.job_ref);
}

#[test]
fn local_pipeline_runs_and_memoizes() {
    let root = temp_dir("job-pipeline");
    let registry = root.join("registry");
    let storage = root.join("storage");
    let cache = root.join("cache");
    let chunks = root.join("chunks");
    let ledger = root.join("ledger");
    let dag_value = pipeline_value().expect("dag");
    let install = install_job_dag(&registry, &dag_value).expect("install");
    assert_eq!(install.decision, "pass");
    let dag = read_job_dag(&registry, &install.job_ref).expect("read dag");
    let options = JobRunOptions {
        registry_root: &registry,
        storage_root: &storage,
        cache_root: &cache,
        chunk_root: &chunks,
        ledger_root: Some(&ledger),
        output_request: None,
    };
    let first = run_job_dag(&dag, &options).expect("first run");
    let second = run_job_dag(&dag, &options).expect("second run");
    assert_eq!(first.output_refs, second.output_refs);
    let second_text = crate::codec::to_text(&second.receipt_value).expect("receipt text");
    assert!(["memo-hit", "stage-receipts-bound"].iter().any(|needle| second_text.contains(needle)));
    let output_text = crate::codec::to_text(&second.output_value).expect("output text");
    assert!(output_text.contains("wrapped"));
}

#[test]
fn reduce_records_deterministic_output() {
    let root = temp_dir("job-reduce");
    let registry = root.join("registry");
    let storage = root.join("storage");
    let cache = root.join("cache");
    let chunks = root.join("chunks");
    let source = test_node_value(
        TestNodeHeader {
            id: "source",
            kind: "source",
        },
        &[],
        &["out".to_string()],
        crate::codec::record("source", vec![crate::codec::record("values", vec![crate::codec::sequence(vec![
            crate::codec::u64_value(1),
            crate::codec::u64_value(2),
            crate::codec::u64_value(3),
        ])])]),
    )
    .expect("source");
    let reduce = test_node_value(
        TestNodeHeader {
            id: "sum",
            kind: "reduce",
        },
        &["in".to_string()],
        &["out".to_string()],
        crate::codec::record("op", vec![crate::codec::string("sum-u64")]),
    )
    .expect("reduce");
    let edge = edge_to("source", ToNode("sum")).expect("edge");
    let dag_value = test_dag_value(vec![source, reduce], vec![edge], &["sum".to_string()]).expect("dag");
    let dag = parse_job_dag_value(&dag_value).expect("parse dag");
    let options = JobRunOptions {
        registry_root: &registry,
        storage_root: &storage,
        cache_root: &cache,
        chunk_root: &chunks,
        ledger_root: None,
        output_request: None,
    };
    let run = run_job_dag(&dag, &options).expect("run");
    assert_eq!(crate::codec::to_text(&run.output_value).expect("output"), "[6]");
}

#[test]
fn trellis_topology_orders_by_canonical_indices_and_rejects_cycles() {
    let a = test_node_value(
        TestNodeHeader { id: "a", kind: "map" },
        &["in".to_string()],
        &["out".to_string()],
        crate::codec::record("op", vec![crate::codec::string("identity")]),
    )
    .expect("a");
    let b = test_node_value(
        TestNodeHeader { id: "b", kind: "map" },
        &["in".to_string()],
        &["out".to_string()],
        crate::codec::record("op", vec![crate::codec::string("identity")]),
    )
    .expect("b");
    let a_node = parse_job_node_value(&a).expect("parse a");
    let b_node = parse_job_node_value(&b).expect("parse b");
    let ordered = execution_order(&[b_node, a_node], &[]).expect("independent order");
    assert_eq!(ordered, vec!["a".to_string(), "b".to_string()]);
    let ab = edge_to("a", ToNode("b")).expect("ab");
    let ba = edge_to("b", ToNode("a")).expect("ba");
    let cyclic = test_dag_value(vec![a, b], vec![ab, ba], &["b".to_string()]).expect("cyclic dag value");
    assert!(parse_job_dag_value(&cyclic).expect_err("cycle rejected").to_string().contains("trellis"));
}

#[test]
fn raw_closure_config_denies_before_execution() {
    // r[verify molten.preserves_value_inspection.ambient_token_denial]
    let source = test_node_value(
        TestNodeHeader {
            id: "source",
            kind: "source",
        },
        &[],
        &["out".to_string()],
        crate::codec::record("source", vec![crate::codec::record("values", vec![crate::codec::sequence(vec![
            crate::codec::string("ok"),
        ])])]),
    )
    .expect("source");
    let bad = test_node_value(
        TestNodeHeader { id: "bad", kind: "map" },
        &["in".to_string()],
        &["out".to_string()],
        crate::codec::record("host-path", vec![crate::codec::string("/bin/echo")]),
    );
    assert!(bad.expect_err("bad config").to_string().contains("mobile/ambient"));
    let edge = edge_to("source", ToNode("bad")).expect("edge");
    let bad_node = crate::codec::record("job-node-v1", vec![
        crate::codec::string(crate::codec::JOB_DAG_NODE_SCHEMA),
        crate::codec::record("id", vec![crate::codec::string("bad")]),
        crate::codec::record("kind", vec![crate::codec::string("map")]),
        crate::codec::record("stage-artifact", vec![crate::codec::record("none", Vec::new())]),
        crate::codec::record("inputs", vec![ports_sequence(&["in".to_string()])]),
        crate::codec::record("outputs", vec![ports_sequence(&["out".to_string()])]),
        crate::codec::record("config", vec![crate::codec::record("host-path", vec![crate::codec::string(
            "/bin/echo",
        )])]),
        crate::codec::record("effects", vec![crate::codec::sequence(Vec::new())]),
        crate::codec::record("policy", vec![crate::codec::sequence(Vec::new())]),
        crate::codec::record("evidence", vec![crate::codec::sequence(Vec::new())]),
        checks_value(&["stage-artifact-not-closure"]),
    ]);
    let dag = test_dag_value(vec![source, bad_node], vec![edge], &["bad".to_string()]).expect("dag");
    assert!(parse_job_dag_value(&dag).expect_err("parse rejects").to_string().contains("mobile/ambient"));
}

#[test]
fn rendered_ambient_looking_string_is_not_a_structural_token() {
    let node = test_node_value(
        TestNodeHeader {
            id: "string-only",
            kind: "map",
        },
        &["in".to_string()],
        &["out".to_string()],
        crate::codec::string("<host-path \"diagnostic-looking\">"),
    )
    .expect("rendered-looking string is inert");
    let text = crate::codec::to_text(&node).expect("node text");
    assert!(text.contains("host-path"));
}

#[hegel::test(test_cases = 10)]
fn hegel_dag_hash_and_memo_key_are_stable(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(1_000_000));
    let dag = fixture_value(if salt.is_multiple_of(2) { "identity" } else { "count" });
    let first = parse_job_dag_value(&dag).expect("first");
    let second = parse_job_dag_value(
        &crate::codec::parse_text(&crate::codec::to_text(&dag).expect("text")).expect("parse text"),
    )
    .expect("second");
    assert_eq!(first.job_ref, second.job_ref);
    assert_eq!(
        execution_order(&first.nodes, &first.edges).expect("order"),
        execution_order(&second.nodes, &second.edges).expect("order")
    );
}

#[test]
fn planning_profile_and_fusion_preview_are_canonical_and_conservative() {
    let root = temp_dir("job-planning");
    let dag_value = pipeline_value().expect("dag");
    let dag = parse_job_dag_value(&dag_value).expect("parse dag");
    let plan = plan_job_dag(&dag, None).expect("plan");
    assert_eq!(plan.stage_order.first(), Some(&"source".to_string()));
    assert!(crate::codec::to_text(&plan.value).expect("plan text").contains("trellis-topo-order"));
    let profile = profile_job_dag(&dag, None, Some(&root.join("cache"))).expect("profile");
    assert_eq!(profile.stage_count, 4);
    assert!(crate::codec::to_text(&profile.value).expect("profile text").contains("no-wall-clock-time"));
    let fusion = fusion_preview_job_dag(&dag, None).expect("fusion");
    assert!(fusion.chains.iter().any(|chain| chain == &vec!["filter".to_string(), "map".to_string()]));

    let policy_ref = test_ref("fusion-policy");
    let left = job_node_value(NodeValueInput {
        id: "left",
        kind: "map",
        stage_artifact_ref: None,
        input_ports: &["in".to_string()],
        output_ports: &["out".to_string()],
        config: crate::codec::record("op", vec![crate::codec::string("identity")]),
        effect_manifest_refs: &[],
        policy_refs: std::slice::from_ref(&policy_ref),
        evidence_refs: &[],
    })
    .expect("left");
    let right = test_node_value(
        TestNodeHeader {
            id: "right",
            kind: "filter",
        },
        &["in".to_string()],
        &["out".to_string()],
        crate::codec::record("op", vec![crate::codec::string("keep-all")]),
    )
    .expect("right");
    let edge = edge_to("left", ToNode("right")).expect("edge");
    let boundary = test_dag_value(vec![left, right], vec![edge], &["right".to_string()]).expect("boundary dag");
    let boundary = parse_job_dag_value(&boundary).expect("boundary parse");
    assert!(fusion_preview_job_dag(&boundary, None).expect("boundary fusion").chains.is_empty());
}

struct ToNode<'a>(&'a str);

fn edge_to(from_node: &str, to_node: ToNode<'_>) -> Result<IoValue> {
    stream_edge_value(StreamEdge {
        from_node,
        to_node: to_node.0,
    })
}

#[test]
fn planning_and_profile_reject_output_requests_for_missing_roots() {
    let root = temp_dir("job-output-root-missing");
    let dag_value = pipeline_value().expect("dag");
    let dag = parse_job_dag_value(&dag_value).expect("parse dag");
    let missing_roots = vec!["missing".to_string()];
    let request = job_output_request_value(OutputRequestValueInput {
        dag_ref: &dag.job_ref,
        roots: &missing_roots,
        materialization: "inline",
        policy_refs: &[],
        handler_profile_ref: None,
        seed_config_ref: None,
    })
    .expect("syntactically valid output request");

    let plan_error = plan_job_dag(&dag, Some(&request)).expect_err("plan rejects missing output root");
    assert!(plan_error.to_string().contains("job output root missing is not a node"));
    let profile_error = profile_job_dag(&dag, Some(&request), Some(&root.join("cache")))
        .expect_err("profile rejects missing output root");
    assert!(profile_error.to_string().contains("job output root missing is not a node"));
    let run_error = run_job_dag(&dag, &JobRunOptions {
        registry_root: &root.join("registry"),
        storage_root: &root.join("storage"),
        cache_root: &root.join("cache"),
        chunk_root: &root.join("chunks"),
        ledger_root: None,
        output_request: Some(request),
    })
    .expect_err("run rejects missing output root before stage execution");
    assert!(run_error.to_string().contains("job output root missing is not a node"));
}

#[test]
fn profile_reports_a_bad_topology_before_an_unreadable_cache() {
    let root = temp_dir("job-profile-precedence");
    let cache_file = root.join("cache-file");
    std::fs::write(&cache_file, b"not an eval cache").expect("cache file");
    let dag = parse_job_dag_value(&pipeline_value().expect("dag")).expect("parse dag");
    let cache_error = profile_job_dag(&dag, None, Some(&cache_file)).expect_err("unreadable cache");
    assert!(!cache_error.to_string().contains("trellis"), "{cache_error}");
    let mut cyclic = dag.clone();
    let forward = cyclic.edges[0].clone();
    cyclic.edges.push(StageEdge {
        from_node: forward.to_node.clone(),
        to_node: forward.from_node.clone(),
        ..forward
    });
    let error = profile_job_dag(&cyclic, None, Some(&cache_file)).expect_err("cyclic graph");
    let expected = "trellis topo_sort rejected cyclic job dag";
    assert!(matches!(&error, Failure::InvalidHarness(message) if message == expected), "{error:?}");
}
