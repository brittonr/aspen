//! A test-only ordering oracle and small graph fixtures. The shell binds Trellis; this oracle is
//! Kahn's algorithm taking the smallest ready index, enough to exercise the kernel's checks.

use molten_preserves_core::build::*;

use crate::graph::*;
use crate::ordering::*;
use crate::tests::*;

pub(super) type Packed = molten_preserves_core::model::PackedValue;

/// Kahn's algorithm with smallest-index-first; `lie` returns a non-topological order to exercise
/// the kernel's self-check.
pub(super) struct KahnOracle {
    pub(super) lie: bool,
}

pub(super) const ORACLE: KahnOracle = KahnOracle { lie: false };

impl DependencyOracle for KahnOracle {
    fn topological_order(&self, edges: &[(u64, u64)], node_count: u64) -> Option<Vec<u64>> {
        let mut remaining = (0..node_count).collect::<Vec<_>>();
        let mut order = Vec::with_capacity(remaining.len());
        while !remaining.is_empty() {
            let ready = remaining
                .iter()
                .copied()
                .find(|node| !edges.iter().any(|(from, to)| to == node && remaining.contains(from)))?;
            remaining.retain(|node| *node != ready);
            order.push(ready);
        }
        if self.lie {
            order.reverse();
        }
        Some(order)
    }

    fn is_topological_order(&self, edges: &[(u64, u64)], node_count: u64, order: &[u64]) -> bool {
        let position = |node: u64| order.iter().position(|candidate| *candidate == node);
        let is_permutation = u64::try_from(order.len()).is_ok_and(|len| len == node_count);
        is_permutation
            && edges.iter().all(|(from, to)| match (position(*from), position(*to)) {
                (Some(from), Some(to)) => from < to,
                _ => false,
            })
    }

    fn deps_satisfied(&self, deps: &[u64], completed: &[u64]) -> bool {
        deps.iter().all(|dep| completed.contains(dep))
    }

    fn unsatisfied_count(&self, deps: &[u64], completed: &[u64]) -> u64 {
        deps.iter().filter(|dep| !completed.contains(dep)).map(|_| 1).sum()
    }
}

pub(super) fn test_ref(label: &str) -> String {
    content_ref_from_bytes(label.as_bytes())
}

pub(super) struct NodeSpec<'a> {
    pub(super) id: &'a str,
    pub(super) kind: &'a str,
}

pub(super) struct EdgeSpec<'a> {
    pub(super) from: &'a str,
    pub(super) to: &'a str,
}

pub(super) fn node(spec: NodeSpec<'_>, config: Packed) -> Packed {
    let ports = ["in".to_string()];
    let outputs = ["out".to_string()];
    stage_node_value(
        NodeValueInput {
            id: spec.id,
            kind: spec.kind,
            stage_artifact_ref: None,
            input_ports: &ports,
            output_ports: &outputs,
            config,
            effect_manifest_refs: &[],
            policy_refs: &[],
            evidence_refs: &[],
        },
        &CanonicalOrder,
    )
    .expect("node")
}

pub(super) fn edge(spec: EdgeSpec<'_>) -> Packed {
    stage_edge_value(EdgeValueInput {
        from_node: spec.from,
        from_port: "out",
        to_node: spec.to,
        to_port: "in",
        schema_ref: None,
        partitioning: "single",
        materialization: "stream",
    })
    .expect("edge")
}

pub(super) fn values(items: &[u64]) -> Packed {
    sequence(items.iter().copied().map(u64_value).collect())
}

pub(super) fn op(name: &str) -> Packed {
    record("op", vec![string(name)])
}

pub(super) fn source_config() -> Packed {
    record("source", vec![record("values", vec![values(&[1, 2, 3])])])
}

/// `source -> map -> filter -> out` with one policy ref on the graph.
pub(super) fn chain_value() -> Packed {
    workflow_value_fixture(
        vec![
            node(
                NodeSpec {
                    id: "source",
                    kind: "source",
                },
                source_config(),
            ),
            node(NodeSpec { id: "map", kind: "map" }, op("identity")),
            node(
                NodeSpec {
                    id: "filter",
                    kind: "filter",
                },
                op("keep-all"),
            ),
            node(
                NodeSpec {
                    id: "out",
                    kind: "materialize",
                },
                record("materialize", vec![string("inline")]),
            ),
        ],
        vec![
            edge(EdgeSpec {
                from: "source",
                to: "map",
            }),
            edge(EdgeSpec {
                from: "map",
                to: "filter",
            }),
            edge(EdgeSpec {
                from: "filter",
                to: "out",
            }),
        ],
        &["out".into()],
    )
}

pub(super) fn workflow_value_fixture(nodes: Vec<Packed>, edges: Vec<Packed>, roots: &[String]) -> Packed {
    workflow_value(WorkflowValueInput {
        nodes,
        edges,
        output_roots: roots,
        schema_refs: &[],
        effect_manifest_refs: &[],
        policy_refs: &[test_ref("graph-policy")],
        evidence_refs: &[],
    })
    .expect("dag")
}

pub(super) fn parse(value: &Packed) -> crate::denial::Result<WorkflowTopology> {
    parse_workflow_value(value, &ORACLE, &LegacyOnly, &CanonicalOrder)
}

/// Replace field `index` of the record `value`.
pub(super) fn with_field(value: &Packed, index: usize, field: Packed) -> Packed {
    let Packed::Record(record) = value else {
        panic!("expected record");
    };
    let mut record = record.clone();
    record.fields[index] = field;
    Packed::Record(record)
}
