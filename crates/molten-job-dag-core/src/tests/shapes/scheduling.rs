//! Execution plans, readiness, output routing, and sinks.

use molten_preserves_core::build::*;

use super::support::*;
use crate::graph::*;
use crate::ordering::*;

/// `a -> b`, `a -> c`, `b -> d`, `c -> d`, built with ids out of lexical order.
fn diamond() -> WorkflowTopology {
    let nodes = vec![
        node(NodeSpec { id: "d", kind: "map" }, op("identity")),
        node(NodeSpec { id: "c", kind: "map" }, op("identity")),
        node(NodeSpec { id: "b", kind: "map" }, op("identity")),
        node(
            NodeSpec {
                id: "a",
                kind: "source",
            },
            source_config(),
        ),
    ];
    let edges = vec![
        edge(EdgeSpec { from: "a", to: "b" }),
        edge(EdgeSpec { from: "a", to: "c" }),
        edge(EdgeSpec { from: "b", to: "d" }),
        edge(EdgeSpec { from: "c", to: "d" }),
    ];
    let dag = parse(&workflow_value_fixture(nodes, edges, &["d".into()])).expect("diamond");
    assert_eq!(dag.nodes.len(), 4);
    assert_eq!(dag.edges.len(), 4);
    dag
}

#[test]
fn plans_index_sorted_ids_and_record_dependencies() {
    let dag = diamond();
    let plan = execution_plan(&dag.nodes, &dag.edges, &ORACLE).expect("plan");
    assert_eq!(plan.order_ids, ["a", "b", "c", "d"]);
    assert_eq!(plan.node_index.get("c"), Some(&2));
    assert_eq!(plan.dependency_indices.get("d"), Some(&vec![1, 2]));
    assert_eq!(plan.dependency_indices.get("a"), Some(&Vec::new()));
    assert_eq!(dependency_ids(&plan, "d").expect("ids"), ["b", "c"]);
    assert_eq!(execution_order(&dag.nodes, &dag.edges, &ORACLE).expect("order"), plan.order_ids);
}

#[test]
fn readiness_requires_every_dependency() {
    let dag = diamond();
    let plan = execution_plan(&dag.nodes, &dag.edges, &ORACLE).expect("plan");
    assert!(dependencies_ready(&plan, "a", &[], &ORACLE));
    assert!(!dependencies_ready(&plan, "d", &[0, 1], &ORACLE));
    assert!(dependencies_ready(&plan, "d", &[0, 1, 2], &ORACLE));
}

#[test]
fn inputs_route_by_port_then_producer_and_require_completed_producers() {
    let dag = diamond();
    let plan = execution_plan(&dag.nodes, &dag.edges, &ORACLE).expect("plan");
    let sink = find_stage_node(&dag.nodes, "d").expect("d");
    let mut outputs = vec![None, Some(vec![u64_value(1)]), Some(vec![u64_value(2)]), None];
    assert_eq!(gather_inputs(sink, &dag.edges, &outputs, &plan).expect("inputs"), [u64_value(1), u64_value(2)]);
    outputs[2] = None;
    let missing = gather_inputs(sink, &dag.edges, &outputs, &plan).expect_err("c not run");
    assert_eq!(missing.to_string(), "job edge input from c not available");
    assert!(find_stage_node(&dag.nodes, "ghost").is_err());
}

#[test]
fn sinks_and_combined_policy_refs_are_sorted_and_distinct() {
    let dag = diamond();
    assert_eq!(sink_nodes(&dag).expect("sinks"), ["d"]);
    let refs = combined_policy_refs::<Packed, Packed>(&dag, &[test_ref("graph-policy"), test_ref("x")], None);
    let mut expected = vec![test_ref("graph-policy"), test_ref("x")];
    expected.sort();
    assert_eq!(refs, expected);
}

fn layered_value(edges: &[(u64, u64)], node_count: u64) -> Packed {
    let ids = (0..node_count).map(|index| format!("n{index}")).collect::<Vec<_>>();
    let nodes = ids.iter().map(|id| node(NodeSpec { id, kind: "map" }, op("identity"))).collect();
    let id = |index: u64| ids[usize::try_from(index).expect("generated node index")].as_str();
    let edges = edges
        .iter()
        .map(|(from, to)| {
            edge(EdgeSpec {
                from: id(*from),
                to: id(*to),
            })
        })
        .collect();
    workflow_value_fixture(nodes, edges, &[])
}

#[hegel::test(test_cases = 32)]
fn generated_acyclic_graphs_plan_deterministically_in_dependency_order(tc: hegel::TestCase) {
    let node_count = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(8));
    let edges = (1..node_count)
        .map(|to| (tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(to - 1)), to))
        .collect::<Vec<_>>();
    let dag = parse(&layered_value(&edges, node_count)).expect("acyclic");
    let plan = execution_plan(&dag.nodes, &dag.edges, &ORACLE).expect("plan");
    assert_eq!(execution_plan(&dag.nodes, &dag.edges, &ORACLE).expect("again"), plan);
    for edge in &dag.edges {
        let from = plan.order_ids.iter().position(|id| *id == edge.from_node);
        let to = plan.order_ids.iter().position(|id| *id == edge.to_node);
        assert!(from < to, "{} before {}", edge.from_node, edge.to_node);
    }
}
