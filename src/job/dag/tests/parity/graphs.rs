//! The capture's fixed graphs, rebuilt with the shell's builders: the v1 and sum graphs and the
//! selected-sequence graph.

use super::*;

/// `canonical_hash(string(label))`: the capture's `r(label)`.
pub(super) fn r(label: &str) -> String {
    hashed(&crate::preserves_rail::string(label))
}

pub(super) fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

pub(super) fn u64s(items: &[u64]) -> IoValue {
    crate::preserves_rail::sequence(items.iter().copied().map(crate::preserves_rail::u64_value).collect())
}

fn plain_node(id: &str, kind: &str, config: IoValue) -> IoValue {
    let input_ports = if kind == "source" { Vec::new() } else { ids(&["in"]) };
    test_node_value(id, kind, &input_ports, &ids(&["out"]), config).expect("parity node")
}

fn source_node() -> IoValue {
    let values = crate::preserves_rail::record("values", vec![u64s(&[1, 2, 3])]);
    plain_node("source", "source", crate::preserves_rail::record("source", vec![values]))
}

fn materialize_node() -> IoValue {
    let inline = crate::preserves_rail::string("inline");
    plain_node("out", "materialize", crate::preserves_rail::record("materialize", vec![inline]))
}

fn op(arguments: &[&str]) -> IoValue {
    let arguments = arguments.iter().map(|argument| crate::preserves_rail::string(*argument)).collect();
    crate::preserves_rail::record("op", arguments)
}

fn stream(from_node: &str, to_node: &str) -> IoValue {
    stream_edge_value(from_node, to_node).expect("parity stream edge")
}

fn parsed(value: &IoValue) -> JobDag {
    parse_job_dag_value(value).expect("parity dag")
}

/// source -> map(wrap tagged) -> filter(match-record wrapped) -> out(materialize inline), with
/// graph-level schema, policy and evidence refs.
pub(super) fn v1_dag() -> JobDag {
    parsed(
        &job_dag_value(DagValueInput {
            nodes: vec![
                source_node(),
                plain_node("map", "map", op(&["wrap", "tagged"])),
                plain_node("filter", "filter", op(&["match-record", "wrapped"])),
                materialize_node(),
            ],
            edges: vec![
                stream("source", "map"),
                stream("map", "filter"),
                stream("filter", "out"),
            ],
            output_roots: &ids(&["out"]),
            schema_refs: &[r("parity-dag-schema")],
            effect_manifest_refs: &[],
            policy_refs: &[r("parity-dag-policy")],
            evidence_refs: &[r("parity-dag-evidence")],
        })
        .expect("parity v1 dag value"),
    )
}

/// source -> sum(reduce sum-u64) -> out(materialize inline), with no refs.
pub(super) fn sum_dag() -> JobDag {
    let nodes = vec![
        source_node(),
        plain_node("sum", "reduce", op(&["sum-u64"])),
        materialize_node(),
    ];
    let edges = vec![stream("source", "sum"), stream("sum", "out")];
    parsed(&test_dag_value(nodes, edges, &ids(&["out"])).expect("parity sum dag value"))
}

/// A selected-sequence edge: the control schema on `done` ports, the sequence schema otherwise.
pub(super) fn selected_edge(from_node: &str, from_port: &str, to_node: &str, to_port: &str) -> IoValue {
    let schema = if from_port == "done" {
        selected_control_schema()
    } else {
        selected_sequence_schema()
    };
    let schema = schema.expect("selected schema");
    job_edge_value(EdgeValueInput {
        from_node,
        from_port,
        to_node,
        to_port,
        schema_ref: Some(&schema),
        partitioning: "single",
        materialization: "stream",
    })
    .expect("selected edge")
}

pub(super) fn selected_node(id: &str, operation: &str, payload: &[u64]) -> IoValue {
    selected_node_value(id, operation, u64s(payload)).expect("selected node")
}

/// gate(source-u64 []) -done->after-> source(source-u64 [1 2 3]) -> ident(identity-u64) ->
/// total(sum-u64).
pub(super) fn selected_value() -> IoValue {
    selected_dag_value(DagValueInput {
        nodes: vec![
            selected_node("gate", "source-u64", &[]),
            selected_node("source", "source-u64", &[1, 2, 3]),
            selected_node("ident", "identity-u64", &[]),
            selected_node("total", "sum-u64", &[]),
        ],
        edges: vec![
            selected_edge("gate", "done", "source", "after"),
            selected_edge("source", "out", "ident", "in"),
            selected_edge("ident", "out", "total", "in"),
        ],
        output_roots: &ids(&["total"]),
        schema_refs: &[],
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("selected dag value")
}

pub(super) fn selected_dag() -> JobDag {
    parsed(&selected_value())
}
