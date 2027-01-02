//! Graph builders and parsers: identity, uniqueness, routing, acyclicity, ambient tokens, and the
//! selected-sequence admission port.

use molten_preserves_core::build::*;

use super::support::*;
use crate::graph::*;
use crate::tests::*;

fn message(result: crate::denial::Result<WorkflowTopology>) -> String {
    result.expect_err("refused").to_string()
}

#[test]
fn chain_parses_with_canonical_identity() {
    let value = chain_value();
    let dag = parse(&value).expect("chain");
    assert_eq!(dag.job_ref, canonical_hash(&value));
    assert_eq!(dag.version, "v1");
    assert_eq!(dag.nodes.iter().map(|node| node.id.as_str()).collect::<Vec<_>>(), [
        "source", "map", "filter", "out"
    ]);
    assert_eq!(dag.edges.len(), 3);
    assert_eq!(dag.output_roots, ["out"]);
    assert_eq!(dag.policy_refs, [test_ref("graph-policy")]);
    assert_eq!(parse(&value).expect("again"), dag, "parsing is deterministic");
}

#[test]
fn duplicate_ids_unknown_edges_and_roots_are_refused() {
    let duplicate = workflow_value_fixture(
        vec![
            node(
                NodeSpec {
                    id: "a",
                    kind: "source",
                },
                source_config(),
            ),
            node(NodeSpec { id: "a", kind: "map" }, op("identity")),
        ],
        vec![],
        &[],
    );
    assert_eq!(message(parse(&duplicate)), "duplicate job node id a");
    let dangling = workflow_value_fixture(
        vec![node(
            NodeSpec {
                id: "a",
                kind: "source",
            },
            source_config(),
        )],
        vec![edge(EdgeSpec { from: "a", to: "ghost" })],
        &[],
    );
    assert_eq!(message(parse(&dangling)), "job edge to unknown node ghost");
    let root = workflow_value_fixture(
        vec![node(
            NodeSpec {
                id: "a",
                kind: "source",
            },
            source_config(),
        )],
        vec![],
        &["ghost".into()],
    );
    assert_eq!(message(parse(&root)), "job output root ghost is not a node");
    let empty = workflow_value_fixture(vec![], vec![], &[]);
    assert_eq!(message(parse(&empty)), "job dag requires at least one node");
}

#[test]
fn cycles_and_untrusted_orders_are_refused() {
    let cyclic = workflow_value_fixture(
        vec![
            node(NodeSpec { id: "a", kind: "map" }, op("identity")),
            node(NodeSpec { id: "b", kind: "map" }, op("identity")),
        ],
        vec![
            edge(EdgeSpec { from: "a", to: "b" }),
            edge(EdgeSpec { from: "b", to: "a" }),
        ],
        &[],
    );
    assert_eq!(message(parse(&cyclic)), "trellis topo_sort rejected cyclic job dag");
    let lying = KahnOracle { lie: true };
    let refused = parse_workflow_value(&chain_value(), &lying, &LegacyOnly, &CanonicalOrder);
    assert_eq!(message(refused), "trellis topo_sort produced invalid job order");
}

#[test]
fn ambient_tokens_are_refused_by_builder_and_parser() {
    let ambient = record("op", vec![record("command", vec![string("rm")])]);
    let input = NodeValueInput {
        id: "a",
        kind: "map",
        stage_artifact_ref: None,
        input_ports: &[],
        output_ports: &[],
        config: ambient.clone(),
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    };
    let built = stage_node_value(input, &CanonicalOrder).expect_err("builder refuses");
    assert_eq!(built.to_string(), "job stage config contains mobile/ambient token command");
    let clean = node(NodeSpec { id: "a", kind: "map" }, op("identity"));
    let tampered = with_field(&clean, 6, record("config", vec![ambient]));
    let parsed = parse_stage_node_value(&tampered, &CanonicalOrder).expect_err("parser refuses");
    assert_eq!(parsed.to_string(), "job stage config contains mobile/ambient token command");
}

#[test]
fn malformed_fields_are_refused() {
    let value = chain_value();
    let unchecked = with_field(&value, 9, checks_value(&[("no-name-identity", "pass")]));
    assert_eq!(message(parse(&unchecked)), "job dag missing canonical-dag check");
    let versioned = with_field(&value, 1, record("version", vec![string("v9")]));
    assert_eq!(message(parse(&versioned)), "unsupported job dag version v9");
    assert!(parse(&string("not a dag")).is_err());
    assert!(builtin_stage_operation_value("launch-missiles").is_err());
    assert!(builtin_stage_operation_ref("identity").is_ok());
}

struct AdmitAll;

impl SequenceAdmission for AdmitAll {
    fn admit(&self, input: SequenceAdmissionInput<'_>) -> crate::denial::Result<()> {
        assert!(input.nodes_field.symbol_record_fields("nodes", 1).is_some());
        Ok(())
    }
}

fn selected(value: &Packed) -> Packed {
    let Packed::Record(dag) = value else {
        panic!("expected record");
    };
    let mut fields = dag.fields.clone();
    fields[0] = string(SEQUENCE_SCHEMA);
    fields[1] = record("version", vec![string(SEQUENCE_VERSION)]);
    record(SEQUENCE_LABEL, fields)
}

#[test]
fn selected_sequence_graphs_need_registry_admission_and_no_effects() {
    let value = selected(&chain_value());
    assert_eq!(message(parse(&value)), "unsupported selected stage/profile");
    let admitted = parse_workflow_value(&value, &ORACLE, &AdmitAll, &CanonicalOrder).expect("admitted");
    assert_eq!(admitted.version, SEQUENCE_VERSION);
    let effectful = with_field(&value, 6, record("effect-manifests", vec![refs_sequence(&[test_ref("effect")])]));
    let refused = parse_workflow_value(&effectful, &ORACLE, &AdmitAll, &CanonicalOrder);
    assert_eq!(message(refused), "selected sequence profile is pure-only; effects require runtime admission");
}
