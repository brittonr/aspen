use molten_core::dag_sync::*;

const DAG_RECORD_IDENTITY_CONTEXT: &str = "onixresearch.molten.dag-sync.record.identity.v1";
const DAG_NODE_RECORD: &str = "molten-dag-node-v1";
const DAG_ROOT_RECORD: &str = "molten-dag-root-v1";
const DAG_REQUEST_RECORD: &str = "molten-dag-sync-request-v1";
const DAG_PLAN_RECORD: &str = "molten-dag-sync-plan-v1";
const DAG_RESPONSE_RECORD: &str = "molten-dag-sync-response-v1";
const DAG_PROGRESS_RECORD: &str = "molten-dag-sync-progress-v1";
const DAG_RECEIPT_RECORD: &str = "molten-dag-sync-receipt-v1";

// r[impl molten.dag_sync.model]
pub type CanonicalGraphEntry = molten_preserves_shell::CanonicalRecord;

pub fn canonical_graph_node(node: &GraphNode) -> molten_node_host::error::Result<CanonicalGraphEntry> {
    let mut edges = node.edges.clone();
    edges.sort();
    debug_assert_eq!(edges.len(), node.edges.len());
    debug_assert!(edges.windows(2).all(|w| w[0] <= w[1]));
    let value = record(DAG_NODE_RECORD, vec![
        field("node-ref", string(node.node_ref.as_str())),
        field("schema-ref", string(node.schema_ref.as_str())),
        field("payload-ref", optional(node.payload_ref.as_ref().map(DagContentRef::as_str))),
        field("encoded-bytes", number(node.encoded_bytes)),
        field(
            "edges",
            sequence(
                edges
                    .iter()
                    .map(|edge| record("dag-edge", vec![string(edge.kind.as_str()), string(edge.target.as_str())]))
                    .collect(),
            ),
        ),
    ]);
    canonical("node", value)
}

pub fn canonical_graph_root(root: &GraphRoot) -> molten_node_host::error::Result<CanonicalGraphEntry> {
    root.validate_domain().map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("invalid DAG root domain: {issue:?}"))
    })?;
    canonical(
        "root",
        record(DAG_ROOT_RECORD, vec![
            field("root-ref", string(root.root_ref.as_str())),
            field("domain", string(&root.domain)),
            field("node-ref", string(root.node_ref.as_str())),
            field("schema-ref", string(root.schema_ref.as_str())),
        ]),
    )
}

pub fn canonical_graph_request(request: &GraphPullRequest) -> molten_node_host::error::Result<CanonicalGraphEntry> {
    let mut roots = request.root_refs.clone();
    roots.sort();
    let mut available = request.inventory.available.clone();
    available.sort();
    let mut peers = request.peers.clone();
    peers.sort();
    debug_assert_eq!(roots.len(), request.root_refs.len());
    debug_assert_eq!(peers.len(), request.peers.len());
    canonical(
        "request",
        record(DAG_REQUEST_RECORD, vec![
            field("roots", refs(roots.iter().map(DagRootRef::as_str))),
            field("strategy", string(request.strategy.as_str())),
            field("available", sequence(available.iter().map(object_value).collect())),
            field("progress", match request.progress.as_ref() {
                Some(progress) => record("some", vec![progress_value(progress)?]),
                None => record("none", Vec::new()),
            }),
            field("peers", refs(peers.iter().map(GraphPeerId::as_str))),
            field("epoch-ref", string(request.epoch_ref.as_str())),
            field("generation", number(request.generation)),
            field("policy-ref", string(request.policy_ref.as_str())),
            field("bounds", bounds_value(&request.bounds)?),
        ]),
    )
}

pub fn canonical_graph_plan(plan: &GraphPullPlan) -> molten_node_host::error::Result<CanonicalGraphEntry> {
    canonical(
        "plan",
        record(DAG_PLAN_RECORD, vec![
            field("plan-ref", string(plan.plan_ref.as_str())),
            field("epoch-ref", string(plan.epoch_ref.as_str())),
            field("generation", number(plan.generation)),
            field("strategy", string(plan.strategy.as_str())),
            field("roots", refs(plan.roots.iter().map(DagRootRef::as_str))),
            field("schemas", refs(plan.schema_refs.iter().map(DagSchemaRef::as_str))),
            field("peers", refs(plan.peers.iter().map(GraphPeerId::as_str))),
            field("topological-nodes", refs(plan.topological_nodes.iter().map(DagNodeRef::as_str))),
            field("missing", sequence(plan.missing.iter().map(object_value).collect())),
            field(
                "requests",
                sequence(
                    plan.requests
                        .iter()
                        .map(|request| {
                            Ok(record("fetch-request", vec![
                                object_value(&request.object_ref),
                                optional(request.assigned_peer.as_ref().map(GraphPeerId::as_str)),
                                usize_field(request.sequence)?,
                            ]))
                        })
                        .collect::<molten_node_host::error::Result<Vec<_>>>()?,
                ),
            ),
            field("complete", boolean(plan.complete)),
            non_claims(),
        ]),
    )
}

pub fn canonical_graph_response(
    response: &GraphResponseObservation,
) -> molten_node_host::error::Result<CanonicalGraphEntry> {
    canonical(
        "response",
        record(DAG_RESPONSE_RECORD, vec![
            field("epoch-ref", string(response.epoch_ref.as_str())),
            field("generation", number(response.generation)),
            field("object", object_value(&response.object_ref)),
            field("assigned-peer", optional(response.assigned_peer.as_ref().map(GraphPeerId::as_str))),
            field("identity-verified", boolean(response.identity_verified)),
            field("authorization-admitted", boolean(response.authorization_admitted)),
            field("encoded-bytes", number(response.encoded_bytes)),
            non_claims(),
        ]),
    )
}

pub fn canonical_graph_progress(progress: &GraphPullProgress) -> molten_node_host::error::Result<CanonicalGraphEntry> {
    canonical("progress", progress_value(progress)?)
}

// r[impl molten.dag_sync.domain_boundary]
pub fn canonical_graph_receipt(receipt: &GraphPullReceipt) -> molten_node_host::error::Result<CanonicalGraphEntry> {
    let expected_non_claims = DAG_SYNC_NON_CLAIMS.iter().map(ToString::to_string).collect::<Vec<_>>();
    if receipt.non_claims != expected_non_claims {
        return Err(molten_node_host::error::Failure::invalid_harness("DAG-sync receipt non-claims are incomplete"));
    }
    debug_assert_eq!(receipt.non_claims.len(), DAG_SYNC_NON_CLAIMS.len());
    debug_assert!(!receipt.epoch_ref.as_str().is_empty());
    canonical(
        "receipt",
        record(DAG_RECEIPT_RECORD, vec![
            field("decision", string(receipt.decision.as_str())),
            field("plan-ref", optional(receipt.plan_ref.as_ref().map(DagPlanRef::as_str))),
            field("epoch-ref", string(receipt.epoch_ref.as_str())),
            field("generation", number(receipt.generation)),
            field("strategy", string(receipt.strategy.as_str())),
            field("requested", usize_field(receipt.requested)?),
            field("verified", usize_field(receipt.verified)?),
            field("missing", sequence(receipt.missing.iter().map(object_value).collect())),
            field("issues", sequence(receipt.issues.iter().map(|issue| string(issue.as_str())).collect())),
            non_claims(),
        ]),
    )
}

fn progress_value(progress: &GraphPullProgress) -> molten_node_host::error::Result<preserves::IOValue> {
    let mut verified = progress.verified.clone();
    verified.sort();
    Ok(record(DAG_PROGRESS_RECORD, vec![
        field("epoch-ref", string(progress.epoch_ref.as_str())),
        field("generation", number(progress.generation)),
        field("strategy", string(progress.strategy.as_str())),
        field("policy-ref", string(progress.policy_ref.as_str())),
        field("roots", refs(progress.root_refs.iter().map(DagRootRef::as_str))),
        field("schemas", refs(progress.schema_refs.iter().map(DagSchemaRef::as_str))),
        field("peers", refs(progress.peers.iter().map(GraphPeerId::as_str))),
        field("verified", sequence(verified.iter().map(object_value).collect())),
        field("steps-completed", usize_field(progress.steps_completed)?),
    ]))
}

fn bounds_value(bounds: &GraphBounds) -> molten_node_host::error::Result<preserves::IOValue> {
    Ok(record("dag-bounds", vec![
        usize_field(bounds.max_nodes)?,
        usize_field(bounds.max_edges)?,
        usize_field(bounds.max_roots)?,
        usize_field(bounds.max_depth)?,
        number(bounds.max_bytes),
        usize_field(bounds.max_steps)?,
        usize_field(bounds.max_peers)?,
    ]))
}

fn object_value(object: &GraphObjectRef) -> preserves::IOValue {
    record("dag-object", vec![string(object.kind()), string(object.as_str())])
}

fn canonical(kind: &str, value: preserves::IOValue) -> molten_node_host::error::Result<CanonicalGraphEntry> {
    molten_preserves_shell::keyed_canonical_record(
        molten_preserves_shell::KeyedRecordScope {
            context: DAG_RECORD_IDENTITY_CONTEXT,
            kind,
        },
        value,
    )
}

fn non_claims() -> preserves::IOValue {
    field("non-claims", sequence(DAG_SYNC_NON_CLAIMS.iter().map(string).collect()))
}

fn optional(value: Option<&str>) -> preserves::IOValue {
    molten_preserves_shell::optional_string_value(value)
}

fn refs<'a>(values: impl Iterator<Item = &'a str>) -> preserves::IOValue {
    sequence(values.map(string).collect())
}

fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    record(label, vec![value])
}

fn boolean(value: bool) -> preserves::IOValue {
    record(if value { "true" } else { "false" }, Vec::new())
}

fn usize_field(value: usize) -> molten_node_host::error::Result<preserves::IOValue> {
    let Ok(converted) = u64::try_from(value) else {
        return Err(molten_node_host::error::Failure::invalid_harness("DAG record count exceeds u64"));
    };
    Ok(molten_preserves_shell::u64_value(converted))
}

fn number(value: u64) -> preserves::IOValue {
    molten_preserves_shell::u64_value(value)
}

fn string(value: impl AsRef<str>) -> preserves::IOValue {
    molten_preserves_shell::string(value.as_ref())
}

fn sequence(values: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values)
}

fn record(label: &'static str, fields: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::record(label, fields)
}
