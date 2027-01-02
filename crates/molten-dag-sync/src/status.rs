use molten_core::dag_sync::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphTransferOverview {
    pub plan_ref: String,
    pub epoch_ref: String,
    pub generation: u64,
    pub strategy: String,
    pub roots: Vec<String>,
    pub requested: Vec<String>,
    pub verified: Vec<String>,
    pub missing: Vec<String>,
    pub peers: Vec<String>,
    pub resources: Vec<String>,
    pub failures: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub non_claims: Vec<String>,
}

pub fn graph_transfer_overview(outcome: &super::GraphTransferOutcome) -> GraphTransferOverview {
    GraphTransferOverview {
        plan_ref: outcome.plan.plan_ref.as_str().to_string(),
        epoch_ref: outcome.plan.epoch_ref.as_str().to_string(),
        generation: outcome.plan.generation,
        strategy: outcome.plan.strategy.as_str().to_string(),
        roots: outcome.plan.roots.iter().map(DagRootRef::as_str).map(ToString::to_string).collect(),
        requested: outcome.plan.requests.iter().map(|request| request.object_ref.as_str().to_string()).collect(),
        verified: outcome.progress.verified.iter().map(GraphObjectRef::as_str).map(ToString::to_string).collect(),
        missing: outcome.receipt.missing.iter().map(GraphObjectRef::as_str).map(ToString::to_string).collect(),
        peers: outcome.plan.peers.iter().map(GraphPeerId::as_str).map(ToString::to_string).collect(),
        resources: vec![outcome.resource_ref.clone()],
        failures: outcome.receipt.issues.iter().map(|issue| issue.as_str().to_string()).collect(),
        evidence_refs: outcome.evidence_refs.clone(),
        non_claims: outcome.receipt.non_claims.clone(),
    }
}
