use super::*;

// r[verify molten.dag_sync.traversal_core]
#[test]
fn bounded_input_permutations_preserve_plan_identity() {
    let graph = graph();
    let expected = plan_graph_pull(&graph, &request(GraphPullStrategy::StemFirst)).plan.expect("expected plan");
    for rotation in 0..graph.nodes.len() {
        let mut permuted = graph.clone();
        permuted.nodes.rotate_left(rotation);
        for node in &mut permuted.nodes {
            if rotation & EDGE_REVERSE_BIT == 1 {
                node.edges.reverse();
            }
        }
        let actual = plan_graph_pull(&permuted, &request(GraphPullStrategy::StemFirst)).plan.expect("permuted plan");
        assert_eq!(actual.plan_ref, expected.plan_ref);
        assert_eq!(actual.topological_nodes, expected.topological_nodes);
        assert_eq!(actual.requests, expected.requests);
    }
}

// r[verify molten.dag_sync.traversal_core]
#[test]
fn every_hard_bound_and_reference_spelling_fails_closed() {
    let mut nodes = request(GraphPullStrategy::Full);
    nodes.bounds.max_nodes = 1;
    assert!(plan_graph_pull(&graph(), &nodes).issues.contains(&GraphPullError::TooManyNodes));

    let mut edges = request(GraphPullStrategy::Full);
    edges.bounds.max_edges = 1;
    assert!(plan_graph_pull(&graph(), &edges).issues.contains(&GraphPullError::TooManyEdges));

    let mut bytes = request(GraphPullStrategy::Full);
    bytes.bounds.max_bytes = 1;
    assert!(plan_graph_pull(&graph(), &bytes).issues.contains(&GraphPullError::InvalidNodeLength));

    let mut steps = request(GraphPullStrategy::Full);
    steps.bounds.max_steps = 1;
    assert_eq!(plan_graph_pull(&graph(), &steps).issues, vec![GraphPullError::StepBoundExceeded]);

    let mut peers = request(GraphPullStrategy::PeerPartitioned);
    peers.bounds.max_peers = 1;
    assert_eq!(plan_graph_pull(&graph(), &peers).issues, vec![GraphPullError::TooManyPeers]);

    assert_eq!(DagNodeRef::new("sha256:bad"), Err(GraphPointerError::UnsupportedAlgorithm));
    assert_eq!(DagNodeRef::new("blake3:ab"), Err(GraphPointerError::WrongDigestLength));
    assert_eq!(
        DagNodeRef::new(format!("blake3:{}", "G".repeat(DIGEST_HEX_LENGTH))),
        Err(GraphPointerError::InvalidDigestSpelling)
    );
}

// r[verify molten.dag_sync.resume_fencing]
#[test]
fn stale_resume_epoch_policy_strategy_and_object_fail_closed() {
    let mut resume = request(GraphPullStrategy::Resumable);
    resume.progress = Some(progress(&resume, vec![GraphObjectRef::Node(node_ref('a'))]));

    let mut epoch = resume.clone();
    epoch.progress.as_mut().expect("progress").epoch_ref = DagEpochRef::new(digest('7')).expect("epoch");
    assert_eq!(plan_graph_pull(&graph(), &epoch).issues, vec![GraphPullError::ProgressEpochMismatch]);

    let mut policy = resume.clone();
    policy.progress.as_mut().expect("progress").policy_ref = DagPolicyRef::new(digest('7')).expect("policy");
    assert_eq!(plan_graph_pull(&graph(), &policy).issues, vec![GraphPullError::ProgressPolicyMismatch]);

    let mut strategy = resume.clone();
    strategy.progress.as_mut().expect("progress").strategy = GraphPullStrategy::Full;
    assert_eq!(plan_graph_pull(&graph(), &strategy).issues, vec![GraphPullError::ProgressStrategyMismatch]);

    resume.progress.as_mut().expect("progress").verified.push(GraphObjectRef::Node(node_ref('f')));
    assert_eq!(plan_graph_pull(&graph(), &resume).issues, vec![GraphPullError::ProgressContainsUnknownObject]);
}
