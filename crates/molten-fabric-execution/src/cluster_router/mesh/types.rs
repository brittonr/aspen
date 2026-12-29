//! Location-transparent cluster actor mesh request, receipt, forwarding, and
//! incarnation-fenced failover types for [`super::ClusterActorRouter`].
//!
//! r[impl molten.addressable_actor.location_transparent_cluster_mesh]

use molten_core::addressable_actor::ActorIncarnationFence;
use molten_core::addressable_actor::ActorInvocationDedupKey;
use molten_core::addressable_actor::ActorInvocationOutcomeClass;
use molten_core::fabric_membership::CommittedEpochToken;

use super::super::error::ClusterRouterError;
use super::super::types::ActorPlacementLease;

/// Location-transparent invocation targeting any admitted `actor://<namespace>/<key>` URI
/// from any healthy caller node in the cluster.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClusterInvocationRequest<'a> {
    pub caller_node: &'a str,
    pub actor_uri: &'a str,
    pub logical_request_id: &'a str,
    pub payload: &'a [u8],
    pub now_tick: u64,
}

/// Canonical receipt emitted for a location-transparent cluster actor invocation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClusterInvocationReceipt {
    pub actor_uri: String,
    pub caller_node: String,
    pub owner_node: String,
    pub forwarded: bool,
    pub woke_from_snapshot: bool,
    pub placement_epoch: u64,
    pub incarnation_id: u64,
    pub seq: u64,
    pub logical_request_id: String,
    pub dedup_key: ActorInvocationDedupKey,
    pub after_state_ref: String,
    pub output_ref: String,
    pub outcome: ActorInvocationOutcomeClass,
    pub deduplicated: bool,
}

/// Wire forwarding frame emitted when `caller_node != owner_node`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ForwardedActorFrame {
    pub actor_uri: String,
    pub caller_node: String,
    pub target_owner_node: String,
    pub placement_epoch: u64,
    pub incarnation_id: u64,
    pub dedup_key: ActorInvocationDedupKey,
    pub payload: Vec<u8>,
    pub now_tick: u64,
}

/// Hexagonal transport port used by [`super::ClusterActorRouter`] to forward remote actor
/// invocations across nodes (for example over `IrohPeerMesh`).
pub trait ClusterForwardTransport {
    fn forward(&mut self, frame: &ForwardedActorFrame) -> Result<(), ClusterRouterError>;
}

/// Deterministic in-memory transport recording all forwarded actor frames and supporting
/// optional fault injection for negative verification tests.
#[derive(Clone, Debug, Default)]
pub struct RecordingForwardTransport {
    frames: Vec<ForwardedActorFrame>,
    reject_reason: Option<String>,
}

impl RecordingForwardTransport {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_reject_reason(&mut self, reason: Option<String>) {
        self.reject_reason = reason;
    }

    pub fn frames(&self) -> &[ForwardedActorFrame] {
        &self.frames
    }
}

impl ClusterForwardTransport for RecordingForwardTransport {
    fn forward(&mut self, frame: &ForwardedActorFrame) -> Result<(), ClusterRouterError> {
        if let Some(reason) = &self.reject_reason {
            return Err(ClusterRouterError::ForwardTransportRejected {
                caller_node: frame.caller_node.clone(),
                target_node: frame.target_owner_node.clone(),
                reason: reason.clone(),
            });
        }
        self.frames.push(frame.clone());
        Ok(())
    }
}

/// Explicit owner-side write attempt carrying a presented `(placement_epoch, incarnation_id)`
/// fence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FencedWriteAttempt<'a> {
    pub actor_uri: &'a str,
    pub node_id: &'a str,
    pub presented_fence: ActorIncarnationFence,
    pub logical_request_id: &'a str,
    pub payload: &'a [u8],
    pub now_tick: u64,
}

/// Input bundle for recording an interrupted external effect whose outcome is `Uncertain`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UncertainEffectInput<'a> {
    pub actor_uri: &'a str,
    pub logical_request_id: &'a str,
    pub effect_ref: &'a str,
}

/// Persisted marker preserving post-effect uncertainty for a logical request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UncertainEffectRecord {
    pub actor_uri: String,
    pub logical_request_id: String,
    pub effect_ref: String,
}

/// Receipt returned when a dormant actor is woken from a verified durable snapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DormantWakeReceipt {
    pub actor_uri: String,
    pub owner_node: String,
    pub placement_epoch: u64,
    pub incarnation_id: u64,
    pub restored_seq: u64,
    pub verified_snapshot_ref: String,
}

/// Request bundle for Raft-epoch-fenced actor failover to a healthy cluster node.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RaftFailoverRequest<'a> {
    pub actor_uri: &'a str,
    pub next_epoch: CommittedEpochToken,
    pub target_node: Option<&'a str>,
    pub now_tick: u64,
}

/// Receipt emitted on Raft-fenced actor failover advancing `(placement_epoch, incarnation_id)`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RaftFailoverReceipt {
    pub actor_uri: String,
    pub previous_owner: String,
    pub previous_fence: ActorIncarnationFence,
    pub new_owner: String,
    pub new_fence: ActorIncarnationFence,
    pub membership_epoch: u64,
    pub woke_from_snapshot: bool,
    pub replayed_entries: u64,
    pub verified_state_ref: String,
    pub lease: ActorPlacementLease,
}
