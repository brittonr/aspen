#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldCommitObject {
    pub commit_ref: crate::world_commit::WorldCommitRef,
    pub core: crate::world_commit::WorldCommitCore,
    pub canonical_bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldRootObject {
    pub root: crate::world_commit::WorldRootRef,
    pub schema_ref: crate::dag_sync::DagSchemaRef,
    pub encoded_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldObjectDescriptor {
    pub object_ref: super::super::WorldObjectRef,
    pub domain: super::super::WorldObjectDomain,
    pub schema_ref: crate::dag_sync::DagSchemaRef,
    pub encoded_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldDagProjectionInput {
    pub requested: crate::world_commit::WorldCommitRef,
    pub commits: Vec<WorldCommitObject>,
    pub roots: Vec<WorldRootObject>,
    pub bounds: crate::world_commit::WorldCommitBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldDagProjection {
    pub requested: crate::world_commit::WorldCommitRef,
    pub graph: crate::dag_sync::DagGraph,
    pub objects: Vec<WorldObjectDescriptor>,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldSyncContext {
    pub inventory: Vec<super::super::WorldObjectRef>,
    pub progress: Option<crate::dag_sync::DagSyncProgress>,
    pub peers: Vec<crate::dag_sync::DagPeerId>,
    pub epoch_ref: crate::dag_sync::DagEpochRef,
    pub generation: u64,
    pub policy_ref: crate::dag_sync::DagPolicyRef,
    pub strategy: crate::dag_sync::DagSyncStrategy,
    pub bounds: crate::dag_sync::DagBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldClosurePlan {
    pub projection: WorldDagProjection,
    pub request: crate::dag_sync::DagSyncRequest,
    pub shared_plan: crate::dag_sync::DagSyncPlan,
    pub missing: Vec<super::super::WorldObjectRef>,
    pub complete: bool,
    pub activation_authorized: bool,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldReplicationProfile {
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
pub struct WorldReplicationPlanRequest {
    pub profile: WorldReplicationProfile,
    pub inventory: crate::content_replication::Inventory,
    pub peers: Vec<crate::content_replication::Peer>,
    pub history: Vec<crate::content_replication::PriorOperation>,
    pub observed_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldReplicationPlan {
    pub closure_ref: crate::world_commit::WorldCommitRef,
    pub manifest: crate::content_replication::Manifest,
    pub shared_plan: crate::content_replication::Plan,
    pub activation_authorized: bool,
    pub non_claims: Vec<String>,
}
