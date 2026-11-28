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
pub(crate) const DEFAULT_FIXED_V1_CHUNK_SIZE: u64 = crate::chunk_store::DEFAULT_FIXED_V1_CHUNK_SIZE;

pub(crate) fn test_node_value(
    id: &str,
    kind: &str,
    input_ports: &[String],
    output_ports: &[String],
    config: IoValue,
) -> Result<IoValue> {
    job_node_value(NodeValueInput {
        id,
        kind,
        stage_artifact_ref: None,
        input_ports,
        output_ports,
        config,
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
}

pub(crate) fn stream_edge_value(from_node: &str, to_node: &str) -> Result<IoValue> {
    job_edge_value(EdgeValueInput {
        from_node,
        from_port: "out",
        to_node,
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
        "source",
        "source",
        &[],
        &["out".to_string()],
        crate::preserves_rail::record("source", vec![crate::preserves_rail::record("values", vec![
            crate::preserves_rail::sequence(vec![
                crate::preserves_rail::record("keep", vec![crate::preserves_rail::string("a")]),
                crate::preserves_rail::record("drop", vec![crate::preserves_rail::string("b")]),
                crate::preserves_rail::record("keep", vec![crate::preserves_rail::string("c")]),
            ]),
        ])]),
    )?;
    let filter = test_node_value(
        "filter",
        "filter",
        &["in".to_string()],
        &["out".to_string()],
        crate::preserves_rail::record("op", vec![
            crate::preserves_rail::string("match-record"),
            crate::preserves_rail::string("keep"),
        ]),
    )?;
    let map = test_node_value(
        "map",
        "map",
        &["in".to_string()],
        &["out".to_string()],
        crate::preserves_rail::record("op", vec![
            crate::preserves_rail::string("wrap"),
            crate::preserves_rail::string("item"),
        ]),
    )?;
    let materialize = test_node_value(
        "out",
        "materialize",
        &["in".to_string()],
        &["out".to_string()],
        crate::preserves_rail::record("materialize", vec![crate::preserves_rail::string("inline")]),
    )?;
    let e1 = stream_edge_value("source", "filter")?;
    let e2 = stream_edge_value("filter", "map")?;
    let e3 = stream_edge_value("map", "out")?;
    test_dag_value(vec![source, filter, map, materialize], vec![e1, e2, e3], &["out".to_string()])
}

pub(crate) fn fixture_value(operation: &str) -> IoValue {
    let source = test_node_value(
        "source",
        "source",
        &[],
        &["out".to_string()],
        crate::preserves_rail::record("source", vec![crate::preserves_rail::record("values", vec![
            crate::preserves_rail::sequence(vec![
                crate::preserves_rail::string("a"),
                crate::preserves_rail::string("b"),
            ]),
        ])]),
    )
    .expect("source");
    let stage_kind = if operation == "count" { "reduce" } else { "map" };
    let stage = test_node_value(
        "stage",
        stage_kind,
        &["in".to_string()],
        &["out".to_string()],
        crate::preserves_rail::record("op", vec![crate::preserves_rail::string(operation)]),
    )
    .expect("stage");
    let edge = stream_edge_value("source", "stage").expect("edge");
    test_dag_value(vec![source, stage], vec![edge], &["stage".to_string()]).expect("dag")
}

pub(crate) fn test_ref(label: &str) -> String {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record("job-dag-test-ref", vec![
        crate::preserves_rail::string(label),
    ]))
    .expect("test ref")
}

/// A `<checks [<check name "pass">...]>` value, as the shell writes it.
pub(crate) fn checks_value(names: &[&str]) -> IoValue {
    crate::preserves_rail::record("checks", vec![crate::preserves_rail::sequence(
        names
            .iter()
            .map(|name| {
                crate::preserves_rail::record("check", vec![
                    crate::preserves_rail::string(name),
                    crate::preserves_rail::string("pass"),
                ])
            })
            .collect(),
    )])
}

/// A `[<port name <none>>...]` value, as the shell writes node ports.
pub(crate) fn ports_sequence(ports: &[String]) -> IoValue {
    crate::preserves_rail::sequence(
        ports
            .iter()
            .map(|port| {
                crate::preserves_rail::record("port", vec![
                    crate::preserves_rail::string(port),
                    crate::preserves_rail::record("none", Vec::new()),
                ])
            })
            .collect(),
    )
}

/// The Trellis execution order of a graph.
pub(crate) fn execution_order(nodes: &[JobNode], edges: &[JobEdge]) -> Result<Vec<String>> {
    Ok(trellis_execution_plan(nodes, edges)?.kernel.order_ids)
}

/// A node value parsed by the kernel, as the shell's `IOValue` node record.
pub(crate) fn parse_job_node_value(value: &IoValue) -> Result<JobNode> {
    let packed = crate::workload::convert::packed(value)?;
    let order = crate::workload::ports::ValueOrder;
    let node =
        molten_job_dag_core::graph::parse_job_node_value(&packed, &order).map_err(crate::workload::convert::denied)?;
    node.map_values(&mut crate::workload::convert::shell)
}

/// A blob-ref job submission whose executable is the inline `token` record instead of a content
/// ref.
pub(crate) fn inline_token_submission_value(
    salt: u64,
    token: &'static str,
    operation_id: &str,
    authority_ref: &str,
) -> IoValue {
    crate::preserves_rail::record("job-ref-submission-v1", vec![
        crate::preserves_rail::string(crate::preserves_rail::JOB_REF_SUBMISSION_SCHEMA),
        crate::preserves_rail::record("job-id", vec![crate::preserves_rail::string(format!("job-ref-hegel-{salt}"))]),
        crate::preserves_rail::record("operation-id", vec![crate::preserves_rail::string(operation_id)]),
        crate::preserves_rail::record("executable", vec![crate::preserves_rail::record(token, vec![
            crate::preserves_rail::string("bytes"),
        ])]),
        crate::preserves_rail::record("inputs", vec![crate::preserves_rail::sequence(vec![])]),
        crate::preserves_rail::record("output-mode", vec![crate::preserves_rail::string("chunk-manifest")]),
        crate::preserves_rail::record("input-schemas", vec![refs_sequence(&[])]),
        crate::preserves_rail::record("output-schemas", vec![refs_sequence(&[])]),
        crate::preserves_rail::record("effects", vec![refs_sequence(&[])]),
        crate::preserves_rail::record("handler-profile", vec![crate::preserves_rail::string("local-echo-v1")]),
        crate::preserves_rail::record("authority", vec![crate::preserves_rail::string(authority_ref)]),
        crate::preserves_rail::record("policy", vec![refs_sequence(&[])]),
        crate::preserves_rail::record("provenance", vec![refs_sequence(&[])]),
        crate::preserves_rail::record("evidence", vec![refs_sequence(&[])]),
        checks_value(&["content-refs-only", "no-inline-large-bytes"]),
    ])
}

pub(crate) fn temp_dir(name: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_molten_temp_dirs();
    static TEMP_DIR_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nonce = TEMP_DIR_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{name}-{}-{nonce}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}
