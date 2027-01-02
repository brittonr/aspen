use super::*;
use crate::tests::*;

pub(super) fn setup_job_fixture() -> JobSetup {
    let paths = JobPaths::new();
    let (dag_value, dag) = build_job_dag(&paths.registry);
    write_file(&paths.dag_file, &to_text(&dag_value).expect("dag text")).expect("write dag");
    install_job_artifact(&paths, &dag);
    JobSetup {
        target_registry: paths.dir.join("target-registry"),
        dir: paths.dir,
        registry: paths.registry,
        storage: paths.storage,
        cache: paths.cache,
        chunks: paths.chunks,
        ledger_root: paths.ledger_root,
        output: paths.output,
        run_receipt: paths.run_receipt,
        dag,
    }
}

struct JobPaths {
    dir: crate::test_support::ProcessWorkspace,
    registry: PathBuf,
    storage: PathBuf,
    cache: PathBuf,
    chunks: PathBuf,
    ledger_root: PathBuf,
    dag_file: PathBuf,
    output: PathBuf,
    run_receipt: PathBuf,
}

impl JobPaths {
    fn new() -> Self {
        let dir = temp_dir("job-cli");
        Self {
            registry: dir.join("registry"),
            storage: dir.join("storage"),
            cache: dir.join("cache"),
            chunks: dir.join("chunks"),
            ledger_root: dir.join("ledger"),
            dag_file: dir.join("job.preserves"),
            output: dir.join("job-output.preserves"),
            run_receipt: dir.join("job-run-receipt.preserves"),
            dir,
        }
    }
}

fn build_job_dag(registry: &Path) -> (preserves::IOValue, molten::workload::JobDag) {
    let source_stage = install_stage_artifact(registry, "source");
    let reduce_stage = install_stage_artifact(registry, "sum-u64");
    let materialize_stage = install_stage_artifact(registry, "materialize");
    let dag_value = molten::workload::job_dag_value(molten::workload::DagValueInput {
        nodes: vec![
            source_job_node(&source_stage),
            reduce_job_node(&reduce_stage),
            materialize_job_node(&materialize_stage),
        ],
        edges: job_edges(),
        output_roots: &["out".to_string()],
        schema_refs: &[],
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("dag value");
    let dag = molten::workload::parse_job_dag_value(&dag_value).expect("parse dag");
    assert!(!dag.job_ref.is_empty());
    assert_eq!(dag.nodes.len(), 3);
    (dag_value, dag)
}

fn source_job_node(stage_ref: &str) -> preserves::IOValue {
    molten::workload::job_node_value(molten::workload::NodeValueInput {
        id: "source",
        kind: "source",
        stage_artifact_ref: Some(stage_ref),
        input_ports: &[],
        output_ports: &["out".to_string()],
        config: record("source", vec![record("values", vec![molten::codec::sequence(vec![
            molten::codec::u64_value(1),
            molten::codec::u64_value(2),
        ])])]),
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("source node")
}

fn reduce_job_node(stage_ref: &str) -> preserves::IOValue {
    molten::workload::job_node_value(molten::workload::NodeValueInput {
        id: "sum",
        kind: "reduce",
        stage_artifact_ref: Some(stage_ref),
        input_ports: &["in".to_string()],
        output_ports: &["out".to_string()],
        config: record("op", vec![string("sum-u64")]),
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("reduce node")
}

fn materialize_job_node(stage_ref: &str) -> preserves::IOValue {
    molten::workload::job_node_value(molten::workload::NodeValueInput {
        id: "out",
        kind: "materialize",
        stage_artifact_ref: Some(stage_ref),
        input_ports: &["in".to_string()],
        output_ports: &["out".to_string()],
        config: record("materialize", vec![string("inline")]),
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("materialize node")
}

struct EdgeSpec<'a> {
    from_node: &'a str,
    from_port: &'a str,
    to_node: &'a str,
    to_port: &'a str,
}

fn job_edges() -> Vec<preserves::IOValue> {
    vec![
        job_edge(EdgeSpec {
            from_node: "source",
            from_port: "out",
            to_node: "sum",
            to_port: "in",
        }),
        job_edge(EdgeSpec {
            from_node: "sum",
            from_port: "out",
            to_node: "out",
            to_port: "in",
        }),
    ]
}

fn job_edge(spec: EdgeSpec<'_>) -> preserves::IOValue {
    molten::workload::job_edge_value(molten::workload::EdgeValueInput {
        from_node: spec.from_node,
        from_port: spec.from_port,
        to_node: spec.to_node,
        to_port: spec.to_port,
        schema_ref: None,
        partitioning: "single",
        materialization: "stream",
    })
    .expect("job edge")
}

fn install_job_artifact(paths: &JobPaths, dag: &molten::workload::JobDag) {
    run_job_command(JobCommand::Install(cli_job::command::base::Install {
        dag: paths.dag_file.clone(),
        registry: paths.registry.clone(),
        receipt_out: Some(paths.dir.join("job-install-receipt.preserves")),
        artifact_out: Some(paths.dir.join("job-artifact.preserves")),
    }))
    .expect("job install");
    run_job_command(JobCommand::Show(cli_job::command::base::Show {
        job: dag.job_ref.clone(),
        registry: paths.registry.clone(),
    }))
    .expect("job show");
}
