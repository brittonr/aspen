use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const PLAN_IDENTITY_CONTEXT: &str = "onixresearch.molten.dag-sync.plan.identity.v1";

// r[impl molten.dag_sync.strategy_profiles]
pub(super) fn assigned_peer(
    strategy: GraphPullStrategy,
    object_ref: &GraphObjectRef,
    peers: &alloc::collections::BTreeSet<GraphPeerId>,
) -> Option<GraphPeerId> {
    if strategy != GraphPullStrategy::PeerPartitioned || peers.is_empty() {
        return None;
    }
    let digest = blake3::hash(object_ref.as_str().as_bytes());
    let mut prefix = [0_u8; core::mem::size_of::<u64>()];
    prefix.copy_from_slice(&digest.as_bytes()[..core::mem::size_of::<u64>()]);
    let peer_count = u64::try_from(peers.len()).ok()?;
    assert!(peer_count != 0, "nonempty peer set must have a nonzero length");
    let index = usize::try_from(u64::from_be_bytes(prefix) % peer_count).ok()?;
    peers.iter().nth(index).cloned()
}

pub(super) fn progress_schema_refs(
    root_refs: &[DagRootRef],
    roots: &alloc::collections::BTreeMap<DagRootRef, &GraphRoot>,
    reachable: &alloc::collections::BTreeSet<DagNodeRef>,
    nodes: &alloc::collections::BTreeMap<DagNodeRef, &GraphNode>,
) -> Result<Vec<DagSchemaRef>, GraphPullError> {
    let mut schema_refs = alloc::collections::BTreeSet::new();
    for root_ref in root_refs {
        let root = roots.get(root_ref).ok_or(GraphPullError::UnknownRoot)?;
        schema_refs.insert(root.schema_ref.clone());
    }
    for node_ref in reachable {
        let node = nodes.get(node_ref).ok_or(GraphPullError::UnknownEdgeTarget)?;
        schema_refs.insert(node.schema_ref.clone());
    }
    Ok(schema_refs.into_iter().collect())
}

pub(super) struct PlanDigestInput<'a> {
    pub request: &'a GraphPullRequest,
    pub roots: &'a [DagRootRef],
    pub schemas: &'a [DagSchemaRef],
    pub peers: &'a [GraphPeerId],
    pub nodes: &'a [DagNodeRef],
    pub requests: &'a [GraphFetchRequest],
}

// r[impl molten.dag_sync.strategy_profiles]
pub(super) fn identify_plan(input: &PlanDigestInput<'_>) -> Result<DagPlanRef, GraphPullError> {
    let mut hasher = blake3::Hasher::new_derive_key(PLAN_IDENTITY_CONTEXT);
    update(&mut hasher, input.request.epoch_ref.as_str())?;
    update(&mut hasher, &input.request.generation.to_string())?;
    update(&mut hasher, input.request.strategy.as_str())?;
    update(&mut hasher, input.request.policy_ref.as_str())?;
    for root in input.roots {
        update(&mut hasher, root.as_str())?;
    }
    for schema in input.schemas {
        update(&mut hasher, schema.as_str())?;
    }
    for peer in input.peers {
        update(&mut hasher, peer.as_str())?;
    }
    for node in input.nodes {
        update(&mut hasher, node.as_str())?;
    }
    for fetch in input.requests {
        update(&mut hasher, fetch.object_ref.kind())?;
        update(&mut hasher, fetch.object_ref.as_str())?;
        update(&mut hasher, fetch.assigned_peer.as_ref().map_or("", GraphPeerId::as_str))?;
    }
    let plan_ref = DagPlanRef::generated(hasher.finalize());
    debug_assert!(crate::fabric::valid_blake3_ref(plan_ref.as_str()));
    debug_assert_ne!(plan_ref.as_str(), input.request.epoch_ref.as_str());
    Ok(plan_ref)
}

fn update(hasher: &mut blake3::Hasher, value: &str) -> Result<(), GraphPullError> {
    crate::shared::hash_be_len_prefixed_text(hasher, value).ok_or(GraphPullError::StepBoundExceeded)
}
