use super::*;

fn values(items: &[u64]) -> IoValue {
    crate::codec::sequence(items.iter().copied().map(crate::codec::u64_value).collect())
}

struct StageConnection<'a> {
    from: &'a str,
    port: &'a str,
    to: &'a str,
    input: &'a str,
}

fn edge(spec: StageConnection<'_>) -> IoValue {
    let schema = if spec.port == "done" {
        control_schema()
    } else {
        sequence_schema()
    }
    .expect("schema");
    job_edge_value(EdgeValueInput {
        from_node: spec.from,
        from_port: spec.port,
        to_node: spec.to,
        to_port: spec.input,
        schema_ref: Some(&schema),
        partitioning: "single",
        materialization: "stream",
    })
    .expect("edge")
}

fn graph(nodes: Vec<IoValue>, edges: Vec<IoValue>, roots: &[String]) -> Result<IoValue> {
    stage_dag_value(DagValueInput {
        nodes,
        edges,
        output_roots: roots,
        schema_refs: &[],
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
}

fn partition_graph(selected: &str) -> IoValue {
    graph(
        vec![
            stage_node_value(
                StageNodeIdentity {
                    id: "source",
                    operation: "source-u64",
                },
                values(&[1, 2, 3, 4]),
            )
            .expect("source"),
            stage_node_value(
                StageNodeIdentity {
                    id: "split",
                    operation: "partition-even-u64",
                },
                values(&[]),
            )
            .expect("split"),
            stage_node_value(
                StageNodeIdentity {
                    id: "consumer",
                    operation: "identity-u64",
                },
                values(&[]),
            )
            .expect("consumer"),
        ],
        vec![
            edge(StageConnection {
                from: "source",
                port: "out",
                to: "split",
                input: "in",
            }),
            edge(StageConnection {
                from: "split",
                port: selected,
                to: "consumer",
                input: "in",
            }),
        ],
        &["consumer".into()],
    )
    .expect("graph")
}

fn run(value: &IoValue, workspace: &FilePath) -> JobRun {
    run_job_dag_value(value, &JobRunOptions {
        registry_root: &workspace.join("registry"),
        storage_root: &workspace.join("storage"),
        cache_root: &workspace.join("cache"),
        chunk_root: &workspace.join("chunks"),
        ledger_root: None,
        output_request: None,
    })
    .expect("execute actual JobDag")
}

#[path = "../authoring/tests.rs"]
mod authoring;
#[path = "oracle.rs"]
mod oracle;
#[path = "spec/mod.rs"]
mod spec;
