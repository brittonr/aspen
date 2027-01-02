//! Shared builders for the job DAG shell tests: node, edge, and graph values, test refs, check and
//! port values, and temporary roots.

use super::*;

mod installs;
mod relays;
mod replicas;
mod seeding;

pub(crate) use self::installs::*;
pub(crate) use self::relays::*;
pub(crate) use self::replicas::*;
pub(crate) use self::seeding::*;

pub(crate) const JOB_DECISION_PASS: &str = "pass";
pub(crate) const JOB_DECISION_DENY: &str = "deny";

/// The shell's fixed-v1 chunk size for test content.
pub(crate) const DEFAULT_FIXED_V1_CHUNK_SIZE: u64 = crate::blocks::DEFAULT_FIXED_V1_CHUNK_SIZE;

#[derive(Clone, Copy)]
pub(crate) struct TestNodeHeader<'a> {
    pub(crate) id: &'a str,
    pub(crate) kind: &'a str,
}

pub(crate) fn test_node_value(
    header: TestNodeHeader<'_>,
    input_ports: &[String],
    output_ports: &[String],
    config: IoValue,
) -> Result<IoValue> {
    job_node_value(NodeValueInput {
        id: header.id,
        kind: header.kind,
        stage_artifact_ref: None,
        input_ports,
        output_ports,
        config,
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
}

#[derive(Clone, Copy)]
pub(crate) struct StreamEdge<'a> {
    pub(crate) from_node: &'a str,
    pub(crate) to_node: &'a str,
}

pub(crate) fn stream_edge_value(edge: StreamEdge<'_>) -> Result<IoValue> {
    job_edge_value(EdgeValueInput {
        from_node: edge.from_node,
        from_port: "out",
        to_node: edge.to_node,
        to_port: "in",
        schema_ref: None,
        partitioning: "single",
        materialization: "stream",
    })
}

pub(crate) fn test_dag_value(nodes: Vec<IoValue>, edges: Vec<IoValue>, output_roots: &[String]) -> Result<IoValue> {
    job_dag_value(DagValueInput {
        nodes,
        edges,
        output_roots,
        schema_refs: &[],
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
}

pub(crate) fn pipeline_value() -> Result<IoValue> {
    let source = test_node_value(
        TestNodeHeader {
            id: "source",
            kind: "source",
        },
        &[],
        &["out".to_string()],
        crate::codec::record("source", vec![crate::codec::record("values", vec![crate::codec::sequence(vec![
            crate::codec::record("keep", vec![crate::codec::string("a")]),
            crate::codec::record("drop", vec![crate::codec::string("b")]),
            crate::codec::record("keep", vec![crate::codec::string("c")]),
        ])])]),
    )?;
    let filter = test_node_value(
        TestNodeHeader {
            id: "filter",
            kind: "filter",
        },
        &["in".to_string()],
        &["out".to_string()],
        crate::codec::record("op", vec![crate::codec::string("match-record"), crate::codec::string("keep")]),
    )?;
    let map = test_node_value(
        TestNodeHeader { id: "map", kind: "map" },
        &["in".to_string()],
        &["out".to_string()],
        crate::codec::record("op", vec![crate::codec::string("wrap"), crate::codec::string("item")]),
    )?;
    let materialize = test_node_value(
        TestNodeHeader {
            id: "out",
            kind: "materialize",
        },
        &["in".to_string()],
        &["out".to_string()],
        crate::codec::record("materialize", vec![crate::codec::string("inline")]),
    )?;
    let e1 = stream_edge_value(StreamEdge {
        from_node: "source",
        to_node: "filter",
    })?;
    let e2 = stream_edge_value(StreamEdge {
        from_node: "filter",
        to_node: "map",
    })?;
    let e3 = stream_edge_value(StreamEdge {
        from_node: "map",
        to_node: "out",
    })?;
    let dag = test_dag_value(vec![source, filter, map, materialize], vec![e1, e2, e3], &["out".to_string()])?;
    debug_assert!(dag.collect_simple_record("job-dag-v1", None).is_some());
    debug_assert!(!crate::codec::canonical_hash(&dag)?.is_empty());
    Ok(dag)
}

pub(crate) fn fixture_value(operation: &str) -> IoValue {
    let source = test_node_value(
        TestNodeHeader {
            id: "source",
            kind: "source",
        },
        &[],
        &["out".to_string()],
        crate::codec::record("source", vec![crate::codec::record("values", vec![crate::codec::sequence(vec![
            crate::codec::string("a"),
            crate::codec::string("b"),
        ])])]),
    )
    .expect("source");
    let stage_kind = if operation == "count" { "reduce" } else { "map" };
    let stage = test_node_value(
        TestNodeHeader {
            id: "stage",
            kind: stage_kind,
        },
        &["in".to_string()],
        &["out".to_string()],
        crate::codec::record("op", vec![crate::codec::string(operation)]),
    )
    .expect("stage");
    let edge = stream_edge_value(StreamEdge {
        from_node: "source",
        to_node: "stage",
    })
    .expect("edge");
    let dag = test_dag_value(vec![source, stage], vec![edge], &["stage".to_string()]).expect("dag");
    debug_assert!(!operation.is_empty());
    debug_assert!(matches!(stage_kind, "reduce" | "map"));
    dag
}

pub(crate) fn test_ref(label: &str) -> String {
    crate::codec::canonical_hash(&crate::codec::record("job-dag-test-ref", vec![crate::codec::string(label)]))
        .expect("test ref")
}

/// A `<checks [<check name "pass">...]>` value, as the shell writes it.
pub(crate) fn checks_value(names: &[&str]) -> IoValue {
    crate::codec::record("checks", vec![crate::codec::sequence(
        names
            .iter()
            .map(|name| crate::codec::record("check", vec![crate::codec::string(name), crate::codec::string("pass")]))
            .collect(),
    )])
}

/// A `[<port name <none>>...]` value, as the shell writes node ports.
pub(crate) fn ports_sequence(ports: &[String]) -> IoValue {
    crate::codec::sequence(
        ports
            .iter()
            .map(|port| {
                crate::codec::record("port", vec![crate::codec::string(port), crate::codec::record("none", Vec::new())])
            })
            .collect(),
    )
}

/// The Trellis execution order of a graph.
pub(crate) fn execution_order(nodes: &[JobNode], edges: &[StageEdge]) -> Result<Vec<String>> {
    Ok(trellis_execution_plan(nodes, edges)?.kernel.order_ids)
}

/// A node value parsed by the kernel, as the shell's `IOValue` node record.
pub(crate) fn parse_job_node_value(value: &IoValue) -> Result<JobNode> {
    let packed = crate::workload::tree::bridge::convert::packed(value)?;
    let order = crate::workload::tree::bridge::ports::ValueOrder;
    let node = molten_job_dag_core::graph::parse_stage_node_value(&packed, &order)
        .map_err(crate::workload::tree::bridge::convert::denied)?;
    node.map_values(&mut crate::workload::tree::bridge::convert::shell)
}

pub(crate) struct InlineTokenSubmission<'a> {
    pub(crate) salt: u64,
    pub(crate) token: &'static str,
    pub(crate) operation_id: &'a str,
    pub(crate) authority_ref: &'a str,
}

/// A blob-ref job submission whose executable is the inline `token` record instead of a content
/// ref.
pub(crate) fn inline_token_submission_value(input: InlineTokenSubmission<'_>) -> IoValue {
    crate::codec::record("job-ref-submission-v1", vec![
        crate::codec::string(crate::codec::JOB_REF_SUBMISSION_SCHEMA),
        crate::codec::record("job-id", vec![crate::codec::string(format!("job-ref-hegel-{}", input.salt))]),
        crate::codec::record("operation-id", vec![crate::codec::string(input.operation_id)]),
        crate::codec::record("executable", vec![crate::codec::record(input.token, vec![crate::codec::string(
            "bytes",
        )])]),
        crate::codec::record("inputs", vec![crate::codec::sequence(vec![])]),
        crate::codec::record("output-mode", vec![crate::codec::string("chunk-manifest")]),
        crate::codec::record("input-schemas", vec![refs_sequence(&[])]),
        crate::codec::record("output-schemas", vec![refs_sequence(&[])]),
        crate::codec::record("effects", vec![refs_sequence(&[])]),
        crate::codec::record("handler-profile", vec![crate::codec::string("local-echo-v1")]),
        crate::codec::record("authority", vec![crate::codec::string(input.authority_ref)]),
        crate::codec::record("policy", vec![refs_sequence(&[])]),
        crate::codec::record("provenance", vec![refs_sequence(&[])]),
        crate::codec::record("evidence", vec![refs_sequence(&[])]),
        checks_value(&["content-refs-only", "no-inline-large-bytes"]),
    ])
}

pub(crate) fn temp_dir(name: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_temp_dirs();
    static TEMP_DIR_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nonce = TEMP_DIR_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{name}-{}-{nonce}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}
