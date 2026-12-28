//! Fail-closed error types for [`super::ClusterActorRouter`].

use std::fmt;

use super::types::ClusterNodeState;
use super::types::QuarantineReplayCapsule;

/// Fail-closed errors returned by [`super::ClusterActorRouter`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClusterRouterError {
    ZeroLeaseDuration,
    UnknownNode(String),
    NodeUnavailable {
        node_id: String,
        state: ClusterNodeState,
    },
    UnknownActor(String),
    ActorAlreadyPlaced(String),
    ActorQuarantined {
        actor_id: String,
        capsule_ref: String,
    },
    StalePlacementEpoch {
        actor_id: String,
        node_id: String,
        presented_epoch: u64,
        current_epoch: u64,
    },
    NotLeaseOwner {
        actor_id: String,
        presented_node: String,
        actual_owner: String,
    },
    LeaseNotExpired {
        actor_id: String,
        current_owner: String,
        expires_at_tick: u64,
        now_tick: u64,
    },
    LeaseExpired {
        actor_id: String,
        owner_node: String,
        expires_at_tick: u64,
        now_tick: u64,
    },
    SameSourceAndTargetNode(String),
    EpochOverflow {
        actor_id: String,
    },
    SequenceOverflow {
        actor_id: String,
    },
    ModuleDigestMismatch {
        actor_id: String,
        expected: String,
        actual: String,
    },
    PortableSnapshotInvalid {
        actor_id: String,
        reason: String,
    },
    StaleSnapshotSequence {
        actor_id: String,
        snapshot_seq: u64,
        committed_seq: u64,
    },
    Quarantined(Box<QuarantineReplayCapsule>),
}

impl fmt::Display for ClusterRouterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroLeaseDuration => f.write_str("lease duration must be strictly positive"),
            Self::UnknownNode(node) => write!(f, "unknown cluster node '{node}'"),
            Self::NodeUnavailable { node_id, state } => {
                write!(f, "cluster node '{node_id}' is unavailable (state={})", state.as_str())
            }
            Self::UnknownActor(actor) => write!(f, "unknown actor '{actor}'"),
            Self::ActorAlreadyPlaced(actor) => write!(f, "actor '{actor}' is already placed"),
            Self::ActorQuarantined { actor_id, capsule_ref } => {
                write!(f, "actor '{actor_id}' is quarantined (capsule={capsule_ref})")
            }
            Self::StalePlacementEpoch {
                actor_id,
                node_id,
                presented_epoch,
                current_epoch,
            } => write!(
                f,
                "stale placement epoch for actor '{actor_id}' on node '{node_id}': presented {presented_epoch}, current {current_epoch}"
            ),
            Self::NotLeaseOwner {
                actor_id,
                presented_node,
                actual_owner,
            } => write!(f, "node '{presented_node}' is not lease owner of actor '{actor_id}' (owner='{actual_owner}')"),
            Self::LeaseNotExpired {
                actor_id,
                current_owner,
                expires_at_tick,
                now_tick,
            } => write!(
                f,
                "lease for actor '{actor_id}' on '{current_owner}' has not expired (now={now_tick}, expires={expires_at_tick})"
            ),
            Self::LeaseExpired {
                actor_id,
                owner_node,
                expires_at_tick,
                now_tick,
            } => write!(
                f,
                "lease for actor '{actor_id}' on '{owner_node}' expired at tick {expires_at_tick} (now={now_tick})"
            ),
            Self::SameSourceAndTargetNode(node) => {
                write!(f, "failback source and target node must be distinct (both '{node}')")
            }
            Self::EpochOverflow { actor_id } => {
                write!(f, "placement epoch overflow for actor '{actor_id}'")
            }
            Self::SequenceOverflow { actor_id } => {
                write!(f, "sequence counter overflow for actor '{actor_id}'")
            }
            Self::ModuleDigestMismatch {
                actor_id,
                expected,
                actual,
            } => write!(f, "module_blake3 mismatch for actor '{actor_id}': expected {expected}, got {actual}"),
            Self::PortableSnapshotInvalid { actor_id, reason } => {
                write!(f, "invalid portable snapshot for actor '{actor_id}': {reason}")
            }
            Self::StaleSnapshotSequence {
                actor_id,
                snapshot_seq,
                committed_seq,
            } => write!(
                f,
                "stale snapshot sequence for actor '{actor_id}': snapshot seq {snapshot_seq} < committed seq {committed_seq}"
            ),
            Self::Quarantined(capsule) => write!(
                f,
                "actor '{}' quarantined on '{}' at epoch {} seq {} ({})",
                capsule.actor_id,
                capsule.node_id,
                capsule.placement_epoch,
                capsule.failed_seq,
                capsule.reason.kind_str()
            ),
        }
    }
}

impl std::error::Error for ClusterRouterError {}
