//! The capture's fixed graphs, rebuilt with the shell's builders: the v1 and sum graphs and the
//! selected-sequence graph.

use super::*;

/// `canonical_hash(string(label))`: the capture's `r(label)`.
pub(super) fn r(label: &str) -> String {
    hashed(&crate::codec::string(label))
}

pub(super) fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

pub(super) fn u64s(items: &[u64]) -> IoValue {
    crate::codec::sequence(items.iter().copied().map(crate::codec::u64_value).collect())
}

fn plain_node(header: TestNodeHeader<'_>, config: IoValue) -> IoValue {
    let input_ports = if header.kind == "source" {
        Vec::new()
    } else {
        ids(&["in"])
    };
    test_node_value(header, &input_ports, &ids(&["out"]), config).expect("parity node")
}

fn source_node() -> IoValue {
    let values = crate::codec::record("values", vec![u64s(&[1, 2, 3])]);
    plain_node(
        TestNodeHeader {
            id: "source",
            kind: "source",
        },
        crate::codec::record("source", vec![values]),
    )
}

fn materialize_node() -> IoValue {
    let inline = crate::codec::string("inline");
    plain_node(
        TestNodeHeader {
            id: "out",
            kind: "materialize",
        },
        crate::codec::record("materialize", vec![inline]),
    )
}

fn op(arguments: &[&str]) -> IoValue {
    let arguments = arguments.iter().map(|argument| crate::codec::string(*argument)).collect();
    crate::codec::record("op", arguments)
}

fn stream(edge: StreamEdge<'_>) -> IoValue {
    stream_edge_value(edge).expect("parity stream edge")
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
                plain_node(TestNodeHeader { id: "map", kind: "map" }, op(&["wrap", "tagged"])),
                plain_node(
                    TestNodeHeader {
                        id: "filter",
                        kind: "filter",
                    },
                    op(&["match-record", "wrapped"]),
                ),
                materialize_node(),
            ],
            edges: vec![
                stream(StreamEdge {
                    from_node: "source",
                    to_node: "map",
                }),
                stream(StreamEdge {
                    from_node: "map",
                    to_node: "filter",
                }),
                stream(StreamEdge {
                    from_node: "filter",
                    to_node: "out",
                }),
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
        plain_node(
            TestNodeHeader {
                id: "sum",
                kind: "reduce",
            },
            op(&["sum-u64"]),
        ),
        materialize_node(),
    ];
    let edges = vec![
        stream(StreamEdge {
            from_node: "source",
            to_node: "sum",
        }),
        stream(StreamEdge {
            from_node: "sum",
            to_node: "out",
        }),
    ];
    debug_assert_eq!(nodes.len(), 3);
    debug_assert_eq!(edges.len(), 2);
    parsed(&test_dag_value(nodes, edges, &ids(&["out"])).expect("parity sum dag value"))
}

#[derive(Clone, Copy)]
pub(super) struct SelectedEdgeSpec<'a> {
    pub(super) from_node: &'a str,
    pub(super) from_port: &'a str,
    pub(super) to_node: &'a str,
    pub(super) to_port: &'a str,
}

/// A selected-sequence edge: the control schema on `done` ports, the sequence schema otherwise.
pub(super) fn selected_edge(spec: SelectedEdgeSpec<'_>) -> IoValue {
    let schema = if spec.from_port == "done" {
        control_schema()
    } else {
        sequence_schema()
    };
    let schema = schema.expect("selected schema");
    job_edge_value(EdgeValueInput {
        from_node: spec.from_node,
        from_port: spec.from_port,
        to_node: spec.to_node,
        to_port: spec.to_port,
        schema_ref: Some(&schema),
        partitioning: "single",
        materialization: "stream",
    })
    .expect("selected edge")
}

pub(super) fn selected_node(identity: StageNodeIdentity<'_>, payload: &[u64]) -> IoValue {
    stage_node_value(identity, u64s(payload)).expect("selected node")
}

/// gate(source-u64 []) -done->after-> source(source-u64 [1 2 3]) -> ident(identity-u64) ->
/// total(sum-u64).
pub(super) fn selected_value() -> IoValue {
    stage_dag_value(DagValueInput {
        nodes: vec![
            selected_node(
                StageNodeIdentity {
                    id: "gate",
                    operation: "source-u64",
                },
                &[],
            ),
            selected_node(
                StageNodeIdentity {
                    id: "source",
                    operation: "source-u64",
                },
                &[1, 2, 3],
            ),
            selected_node(
                StageNodeIdentity {
                    id: "ident",
                    operation: "identity-u64",
                },
                &[],
            ),
            selected_node(
                StageNodeIdentity {
                    id: "total",
                    operation: "sum-u64",
                },
                &[],
            ),
        ],
        edges: vec![
            selected_edge(SelectedEdgeSpec {
                from_node: "gate",
                from_port: "done",
                to_node: "source",
                to_port: "after",
            }),
            selected_edge(SelectedEdgeSpec {
                from_node: "source",
                from_port: "out",
                to_node: "ident",
                to_port: "in",
            }),
            selected_edge(SelectedEdgeSpec {
                from_node: "ident",
                from_port: "out",
                to_node: "total",
                to_port: "in",
            }),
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
