use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const DIGEST_HEX_LENGTH: usize = 64;
const NODE_BYTES: u64 = 10;
const GENERATION: u64 = 1;
const DEEP_GRAPH_LIMIT: usize = 1;
const EDGE_REVERSE_BIT: usize = 1;

fn digest(byte: char) -> String {
    format!("blake3:{}", byte.to_string().repeat(DIGEST_HEX_LENGTH))
}

fn node_ref(byte: char) -> DagNodeRef {
    DagNodeRef::new(digest(byte)).expect("node ref")
}

fn content_ref(byte: char) -> DagContentRef {
    DagContentRef::new(digest(byte)).expect("content ref")
}

fn edge(kind: GraphEdgeKind, target: char) -> GraphEdge {
    GraphEdge {
        kind,
        target: node_ref(target),
    }
}

fn node(byte: char, payload: char, edges: Vec<GraphEdge>) -> GraphNode {
    GraphNode {
        node_ref: node_ref(byte),
        schema_ref: DagSchemaRef::new(digest('9')).expect("schema"),
        payload_ref: Some(content_ref(payload)),
        encoded_bytes: NODE_BYTES,
        edges,
    }
}

fn graph() -> PullGraph {
    PullGraph {
        roots: vec![GraphRoot {
            root_ref: DagRootRef::new(digest('0')).expect("root"),
            domain: "fixture".to_string(),
            node_ref: node_ref('a'),
            schema_ref: DagSchemaRef::new(digest('9')).expect("schema"),
        }],
        nodes: vec![
            node('a', '1', vec![edge(GraphEdgeKind::Child, 'b'), edge(GraphEdgeKind::Child, 'c')]),
            node('b', '2', vec![edge(GraphEdgeKind::Dependency, 'd')]),
            node('c', '3', vec![edge(GraphEdgeKind::Dependency, 'd')]),
            node('d', '4', Vec::new()),
        ],
    }
}

fn request(strategy: GraphPullStrategy) -> GraphPullRequest {
    GraphPullRequest {
        root_refs: vec![DagRootRef::new(digest('0')).expect("root")],
        strategy,
        inventory: GraphInventory::default(),
        progress: None,
        peers: if strategy == GraphPullStrategy::PeerPartitioned {
            vec![
                GraphPeerId::new("peer-a").expect("peer"),
                GraphPeerId::new("peer-b").expect("peer"),
            ]
        } else {
            Vec::new()
        },
        epoch_ref: DagEpochRef::new(digest('5')).expect("epoch"),
        generation: GENERATION,
        policy_ref: DagPolicyRef::new(digest('6')).expect("policy"),
        bounds: GraphBounds::default(),
    }
}

fn progress(request: &GraphPullRequest, verified: Vec<GraphObjectRef>) -> GraphPullProgress {
    let mut root_refs = request.root_refs.clone();
    root_refs.sort();
    root_refs.dedup();
    let mut peers = request.peers.clone();
    peers.sort();
    peers.dedup();
    GraphPullProgress {
        epoch_ref: request.epoch_ref.clone(),
        generation: request.generation,
        strategy: request.strategy,
        policy_ref: request.policy_ref.clone(),
        root_refs,
        schema_refs: vec![DagSchemaRef::new(digest('9')).expect("schema")],
        peers,
        verified,
        steps_completed: 0,
    }
}

// r[verify molten.dag_sync.traversal_core]
#[test]
fn stable_topology_and_plan_identity_ignore_input_order() {
    let first = plan_graph_pull(&graph(), &request(GraphPullStrategy::StemFirst)).plan.expect("plan");
    let mut reordered = graph();
    reordered.nodes.reverse();
    for node in &mut reordered.nodes {
        node.edges.reverse();
    }
    let second = plan_graph_pull(&reordered, &request(GraphPullStrategy::StemFirst)).plan.expect("reordered plan");
    assert_eq!(first.plan_ref, second.plan_ref);
    assert_eq!(first.topological_nodes, second.topological_nodes);
    assert_eq!(first.requests, second.requests);
    assert_eq!(first.topological_nodes.first(), Some(&node_ref('a')));
    assert_eq!(first.topological_nodes.last(), Some(&node_ref('d')));
}

// r[verify molten.dag_sync.traversal_core]
#[test]
fn cycles_unknown_edges_duplicates_and_bounds_fail_closed() {
    let mut cycle = graph();
    cycle.nodes.last_mut().expect("leaf node").edges.push(edge(GraphEdgeKind::Reference, 'a'));
    assert_eq!(plan_graph_pull(&cycle, &request(GraphPullStrategy::Full)).issues, vec![GraphPullError::Cycle]);

    let mut unknown = graph();
    unknown.nodes.first_mut().expect("root node").edges.push(edge(GraphEdgeKind::Reference, 'e'));
    assert!(
        plan_graph_pull(&unknown, &request(GraphPullStrategy::Full))
            .issues
            .contains(&GraphPullError::UnknownEdgeTarget)
    );

    let mut duplicate = graph();
    let duplicate_node = duplicate.nodes.first().expect("root node").clone();
    duplicate.nodes.push(duplicate_node);
    assert!(
        plan_graph_pull(&duplicate, &request(GraphPullStrategy::Full))
            .issues
            .contains(&GraphPullError::DuplicateNode)
    );

    let mut bounded = request(GraphPullStrategy::Full);
    bounded.bounds.max_depth = DEEP_GRAPH_LIMIT;
    assert_eq!(plan_graph_pull(&graph(), &bounded).issues, vec![GraphPullError::DepthBoundExceeded]);
}

// r[verify molten.dag_sync.strategy_profiles]
// r[verify molten.dag_sync.resume_fencing]
#[test]
fn strategies_are_closed_deterministic_and_resumable() {
    let full = plan_graph_pull(&graph(), &request(GraphPullStrategy::Full)).plan.expect("full");
    let stem = plan_graph_pull(&graph(), &request(GraphPullStrategy::StemFirst)).plan.expect("stem");
    let leaves = plan_graph_pull(&graph(), &request(GraphPullStrategy::LeafOnly)).plan.expect("leaves");
    assert_eq!(full.requests.len(), stem.requests.len());
    assert_eq!(leaves.requests.len(), 1);
    assert_eq!(leaves.requests.first().expect("leaf request").object_ref, GraphObjectRef::Content(content_ref('4')));
    assert_ne!(full.plan_ref, stem.plan_ref);

    let mut resume = request(GraphPullStrategy::Resumable);
    let mut prior = progress(&resume, vec![GraphObjectRef::Node(node_ref('a'))]);
    prior.steps_completed = 1;
    resume.progress = Some(prior);
    let resumed = plan_graph_pull(&graph(), &resume).plan.expect("resume");
    assert!(!resumed.missing.contains(&GraphObjectRef::Node(node_ref('a'))));

    resume.progress.as_mut().expect("progress").generation += 1;
    assert_eq!(plan_graph_pull(&graph(), &resume).issues, vec![GraphPullError::ProgressGenerationMismatch]);
}

// r[verify molten.dag_sync.receiver_driven]
#[test]
fn peer_partition_and_response_admission_are_generation_fenced() {
    let plan = plan_graph_pull(&graph(), &request(GraphPullStrategy::PeerPartitioned))
        .plan
        .expect("partitioned plan");
    assert!(plan.requests.iter().all(|request| request.assigned_peer.is_some()));
    let first = plan.requests.first().expect("request");
    let progress = progress(&request(GraphPullStrategy::PeerPartitioned), Vec::new());
    let observation = GraphResponseObservation {
        epoch_ref: plan.epoch_ref.clone(),
        generation: plan.generation,
        object_ref: first.object_ref.clone(),
        assigned_peer: first.assigned_peer.clone(),
        identity_verified: true,
        authorization_admitted: true,
        encoded_bytes: NODE_BYTES,
    };
    let advanced = admit_graph_response(&plan, &progress, &observation).expect("admitted response");
    assert_eq!(advanced.verified, vec![first.object_ref.clone()]);

    let mut unsolicited = observation.clone();
    unsolicited.object_ref = GraphObjectRef::Node(node_ref('f'));
    assert_eq!(admit_graph_response(&plan, &progress, &unsolicited), Err(GraphPullError::UnsolicitedResponse));
    let mut corrupt = observation.clone();
    corrupt.identity_verified = false;
    assert_eq!(admit_graph_response(&plan, &progress, &corrupt), Err(GraphPullError::ResponseIdentityMismatch));
    let mut unauthorized = observation.clone();
    unauthorized.authorization_admitted = false;
    assert_eq!(admit_graph_response(&plan, &progress, &unauthorized), Err(GraphPullError::ResponseUnauthorized));
    let mut wrong_peer = observation.clone();
    wrong_peer.assigned_peer = Some(GraphPeerId::new("peer-z").expect("peer"));
    assert_eq!(admit_graph_response(&plan, &progress, &wrong_peer), Err(GraphPullError::ResponsePeerMismatch));
    let mut zero_bytes = observation.clone();
    zero_bytes.encoded_bytes = 0;
    assert_eq!(admit_graph_response(&plan, &progress, &zero_bytes), Err(GraphPullError::ResponseByteMismatch));
    let mut stale = observation;
    stale.generation += 1;
    assert_eq!(admit_graph_response(&plan, &progress, &stale), Err(GraphPullError::ResponseGenerationMismatch));
}

// r[verify molten.dag_sync.resume_fencing]
#[test]
fn resume_context_rejects_root_schema_and_peer_drift() {
    let mut request = request(GraphPullStrategy::PeerPartitioned);
    request.progress = Some(progress(&request, vec![GraphObjectRef::Node(node_ref('a'))]));

    let mut root_drift = request.clone();
    root_drift.progress.as_mut().expect("progress").root_refs.clear();
    assert_eq!(plan_graph_pull(&graph(), &root_drift).issues, vec![GraphPullError::ProgressRootMismatch]);

    let mut schema_drift = request.clone();
    schema_drift.progress.as_mut().expect("progress").schema_refs.clear();
    assert_eq!(plan_graph_pull(&graph(), &schema_drift).issues, vec![GraphPullError::ProgressSchemaMismatch]);

    let mut peer_drift = request;
    peer_drift.peers = vec![GraphPeerId::new("peer-c").expect("peer")];
    assert_eq!(plan_graph_pull(&graph(), &peer_drift).issues, vec![GraphPullError::ProgressPeerAssignmentMismatch]);
}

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
