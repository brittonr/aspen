#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaCommitObject {
    pub commit_ref: crate::world_commit::WorldCommitRef,
    pub core: crate::world_commit::RevisionBase,
    pub canonical_bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaRootObject {
    pub root: crate::world_commit::RevisionRootRef,
    pub schema_ref: crate::dag_sync::DagSchemaRef,
    pub encoded_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaObjectDescriptor {
    pub object_ref: super::super::ReplicaObjectRef,
    pub domain: super::super::ReplicaObjectDomain,
    pub schema_ref: crate::dag_sync::DagSchemaRef,
    pub encoded_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaDagProjectionInput {
    pub requested: crate::world_commit::WorldCommitRef,
    pub commits: Vec<ReplicaCommitObject>,
    pub roots: Vec<ReplicaRootObject>,
    pub bounds: crate::world_commit::RevisionBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaDagProjection {
    pub requested: crate::world_commit::WorldCommitRef,
    pub graph: crate::dag_sync::PullGraph,
    pub objects: Vec<ReplicaObjectDescriptor>,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaSyncContext {
    pub inventory: Vec<super::super::ReplicaObjectRef>,
    pub progress: Option<crate::dag_sync::GraphPullProgress>,
    pub peers: Vec<crate::dag_sync::GraphPeerId>,
    pub epoch_ref: crate::dag_sync::DagEpochRef,
    pub generation: u64,
    pub policy_ref: crate::dag_sync::DagPolicyRef,
    pub strategy: crate::dag_sync::GraphPullStrategy,
    pub bounds: crate::dag_sync::GraphBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaBundlePlan {
    pub projection: ReplicaDagProjection,
    pub request: crate::dag_sync::GraphPullRequest,
    pub shared_plan: crate::dag_sync::GraphPullPlan,
    pub missing: Vec<super::super::ReplicaObjectRef>,
    pub complete: bool,
    pub activation_authorized: bool,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaReplicationProfile {
    pub service_id: String,
    pub generation: u64,
    pub membership_epoch: u64,
    pub placement_epoch: u64,
    pub authority_ref: String,
    pub identity_ref: String,
    pub content_profile_ref: String,
    pub transport_profile_ref: String,
    pub retention_policy_ref: String,
    pub evidence_profile_ref: String,
    pub desired_replicas: usize,
    pub minimum_verified_replicas: usize,
    pub minimum_fault_domains: usize,
    pub max_attempts: u32,
    pub max_concurrent_transfers: usize,
    pub max_transfer_bytes: u64,
    pub max_queue_depth: usize,
    pub max_timers: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaReplicationPlanRequest {
    pub profile: ReplicaReplicationProfile,
    pub inventory: crate::content_replication::Inventory,
    pub peers: Vec<crate::content_replication::Peer>,
    pub history: Vec<crate::content_replication::PriorOperation>,
    pub observed_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaReplicationPlan {
    pub closure_ref: crate::world_commit::WorldCommitRef,
    pub manifest: crate::content_replication::Manifest,
    pub shared_plan: crate::content_replication::Plan,
    pub activation_authorized: bool,
    pub non_claims: Vec<String>,
}
