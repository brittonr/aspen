use super::*;

const DIGEST_HEX_LENGTH: usize = 64;
const NODE_BYTES: u64 = 10;
const GENERATION: u64 = 1;
pub(super) const DEFER_AFTER_FIRST_RESPONSE: usize = 1;
pub(super) const EXPECTED_PROJECTED_NODES: usize = 2;

pub(super) fn digest(byte: char) -> String {
    format!("blake3:{}", byte.to_string().repeat(DIGEST_HEX_LENGTH))
}

fn node_ref() -> DagNodeRef {
    DagNodeRef::new(digest('1')).expect("node")
}

pub(super) fn request() -> GraphPullRequest {
    GraphPullRequest {
        root_refs: vec![DagRootRef::new(digest('2')).expect("root")],
        strategy: GraphPullStrategy::Full,
        inventory: GraphInventory::default(),
        progress: None,
        peers: Vec::new(),
        epoch_ref: DagEpochRef::new(digest('3')).expect("epoch"),
        generation: GENERATION,
        policy_ref: DagPolicyRef::new(digest('4')).expect("policy"),
        bounds: GraphBounds::default(),
    }
}

pub(super) fn graph() -> PullGraph {
    PullGraph {
        roots: vec![GraphRoot {
            root_ref: DagRootRef::new(digest('2')).expect("root"),
            domain: "fixture".to_string(),
            node_ref: node_ref(),
            schema_ref: DagSchemaRef::new(digest('5')).expect("schema"),
        }],
        nodes: vec![GraphNode {
            node_ref: node_ref(),
            schema_ref: DagSchemaRef::new(digest('5')).expect("schema"),
            payload_ref: Some(DagContentRef::new(digest('6')).expect("content")),
            encoded_bytes: NODE_BYTES,
            edges: Vec::new(),
        }],
    }
}

// r[verify molten.dag_sync.model]
#[test]
fn canonical_records_are_stable_and_domain_separated() {
    let graph = graph();
    let node = graph.nodes.first().expect("node").clone();
    let root = graph.roots.first().expect("root").clone();
    let first = canonical_graph_node(&node).expect("node record");
    let repeated = canonical_graph_node(&node).expect("repeated node record");
    let root_record = canonical_graph_root(&root).expect("root record");
    let request_record = canonical_graph_request(&request()).expect("request record");
    assert_eq!(first.record_ref, repeated.record_ref);
    assert_eq!(first.bytes, repeated.bytes);
    assert_ne!(first.record_ref, root_record.record_ref);
    assert_ne!(root_record.record_ref, request_record.record_ref);
}

// r[verify molten.dag_sync.domain_boundary]
#[test]
fn receipt_requires_complete_non_claims() {
    let mut receipt = GraphPullReceipt {
        decision: GraphPullDecision::Partial,
        plan_ref: None,
        epoch_ref: DagEpochRef::new(digest('3')).expect("epoch"),
        generation: GENERATION,
        strategy: GraphPullStrategy::Full,
        requested: 1,
        verified: 0,
        missing: vec![GraphObjectRef::Node(node_ref())],
        issues: Vec::new(),
        non_claims: DAG_SYNC_NON_CLAIMS.iter().map(ToString::to_string).collect(),
    };
    assert!(canonical_graph_receipt(&receipt).is_ok());
    receipt.non_claims.pop();
    assert!(canonical_graph_receipt(&receipt).is_err());
}

pub(super) struct Authority;

impl DagAuthorityPort for Authority {
    fn observe_authority(&mut self, plan: &GraphPullPlan) -> molten_node_host::error::Result<AuthorityObservation> {
        Ok(AuthorityObservation {
            authority_ref: digest('7'),
            plan_ref: plan.plan_ref.clone(),
            epoch_ref: plan.epoch_ref.clone(),
            generation: plan.generation,
            admitted: true,
        })
    }
}

pub(super) struct Resources;

impl DagResourcePort for Resources {
    fn reserve(&mut self, plan: &GraphPullPlan) -> molten_node_host::error::Result<ResourceObservation> {
        Ok(ResourceObservation {
            reservation_ref: digest('8'),
            plan_ref: plan.plan_ref.clone(),
            admitted: true,
        })
    }

    fn confirm(
        &mut self,
        plan: &GraphPullPlan,
        _reservation_ref: &str,
    ) -> molten_node_host::error::Result<ResourceObservation> {
        self.reserve(plan)
    }
}

pub(super) struct Transport {
    pub(super) calls: usize,
    pub(super) defer_after: Option<usize>,
}

impl DagTransportPort for Transport {
    fn request(&mut self, request: &GraphFetchRequest) -> molten_node_host::error::Result<TransferOutcome> {
        if self.defer_after == Some(self.calls) {
            return Ok(TransferOutcome::Deferred(digest('a')));
        }
        self.calls += 1;
        Ok(TransferOutcome::Received(TransportEnvelope {
            object_ref: request.object_ref.clone(),
            assigned_peer: request.assigned_peer.clone(),
            encoded_bytes: NODE_BYTES,
            transport_observation_ref: digest('b'),
        }))
    }
}

pub(super) struct Content {
    pub(super) corrupt: bool,
}

impl DagContentVerificationPort for Content {
    fn verify(
        &mut self,
        plan: &GraphPullPlan,
        envelope: &TransportEnvelope,
        _authority_ref: &str,
    ) -> molten_node_host::error::Result<GraphResponseObservation> {
        Ok(GraphResponseObservation {
            epoch_ref: plan.epoch_ref.clone(),
            generation: plan.generation,
            object_ref: envelope.object_ref.clone(),
            assigned_peer: envelope.assigned_peer.clone(),
            identity_verified: !self.corrupt,
            authorization_admitted: true,
            encoded_bytes: envelope.encoded_bytes,
        })
    }
}

pub(super) struct Progress {
    pub(super) loaded: Option<GraphPullProgress>,
    pub(super) stored: Vec<GraphPullProgress>,
    pub(super) events: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
}

impl DagProgressPort for Progress {
    fn load(&mut self, _epoch_ref: &DagEpochRef) -> molten_node_host::error::Result<Option<GraphPullProgress>> {
        Ok(self.loaded.clone())
    }

    fn store(&mut self, progress: &GraphPullProgress) -> molten_node_host::error::Result<String> {
        self.events.borrow_mut().push("store-progress");
        self.stored.push(progress.clone());
        Ok(digest('c'))
    }
}

pub(super) struct Observations {
    pub(super) events: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
}

impl DagObservationPort for Observations {
    fn publish_response(&mut self, _response: &CanonicalGraphEntry) -> molten_node_host::error::Result<()> {
        self.events.borrow_mut().push("publish-response");
        Ok(())
    }

    fn publish_progress(&mut self, _progress: &CanonicalGraphEntry) -> molten_node_host::error::Result<()> {
        self.events.borrow_mut().push("publish-progress");
        Ok(())
    }
}

pub(super) struct Receipts {
    pub(super) events: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
    pub(super) count: usize,
}

impl DagReceiptPort for Receipts {
    fn publish_receipt(&mut self, _receipt: &CanonicalGraphEntry) -> molten_node_host::error::Result<()> {
        self.events.borrow_mut().push("publish-receipt");
        self.count += 1;
        Ok(())
    }
}

// r[verify molten.dag_sync.receiver_driven]
#[test]
fn receiver_driven_shell_persists_each_verified_object_and_receipt_last() {
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut authority = Authority;
    let mut resources = Resources;
    let mut transport = Transport {
        calls: 0,
        defer_after: None,
    };
    let mut content = Content { corrupt: false };
    let mut progress = Progress {
        loaded: None,
        stored: Vec::new(),
        events: events.clone(),
    };
    let mut observations = Observations { events: events.clone() };
    let mut receipts = Receipts {
        events: events.clone(),
        count: 0,
    };
    let outcome = run_graph_transfer(&graph(), request(), GraphTransferPorts {
        authority: &mut authority,
        resources: &mut resources,
        transport: &mut transport,
        content: &mut content,
        progress: &mut progress,
        observations: &mut observations,
        receipts: &mut receipts,
    })
    .expect("complete DAG sync");
    assert_eq!(outcome.receipt.decision, GraphPullDecision::Complete);
    assert!(outcome.receipt.missing.is_empty());
    assert_eq!(progress.stored.len(), outcome.plan.requests.len());
    assert_eq!(receipts.count, 1);
    assert_eq!(events.borrow().last(), Some(&"publish-receipt"));
    let status = graph_transfer_overview(&outcome);
    assert!(status.missing.is_empty());
    assert_eq!(status.non_claims.len(), DAG_SYNC_NON_CLAIMS.len());
    assert_eq!(status.resources, vec![digest('8')]);
    assert!(!status.evidence_refs.is_empty());
}
