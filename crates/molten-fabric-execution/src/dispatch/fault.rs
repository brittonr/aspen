//! Fail-closed error types for [`super::ClusterActorRouter`].

/// Fail-closed errors returned by [`super::ClusterActorRouter`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ClusterRouterError {
    ZeroLeaseDuration,
    UnknownNode(String),
    NodeUnavailable {
        node_id: String,
        state: super::types::ClusterNodeState,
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
    InvalidActorUri {
        uri: String,
        reason: String,
    },
    UncommittedAdvisoryPlacement {
        actor_uri: String,
        reason: String,
    },
    CommittedMembershipEpochRequired,
    InvalidCommittedEpoch {
        reason: String,
    },
    StaleIncarnationFence {
        actor_uri: String,
        node_id: String,
        expected_epoch: u64,
        expected_incarnation: u64,
        actual_epoch: u64,
        actual_incarnation: u64,
    },
    DedupPayloadConflict {
        actor_uri: String,
        logical_request_id: String,
        committed_payload_ref: String,
        incoming_payload_ref: String,
    },
    SnapshotIntegrityMismatch {
        actor_uri: String,
        expected_ref: String,
        actual_ref: String,
    },
    UncertainPostEffectPending {
        actor_uri: String,
        logical_request_id: String,
        effect_ref: String,
    },
    ForwardTransportRejected {
        caller_node: String,
        target_node: String,
        reason: String,
    },
    Quarantined(Box<super::types::QuarantineReplayCapsule>),
}

impl std::fmt::Display for ClusterRouterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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
            Self::StalePlacementEpoch { .. }
            | Self::NotLeaseOwner { .. }
            | Self::LeaseNotExpired { .. }
            | Self::LeaseExpired { .. } => self.fmt_lease_error(f),
            Self::SameSourceAndTargetNode(node) => {
                write!(f, "failback source and target node must be distinct (both '{node}')")
            }
            Self::EpochOverflow { actor_id } => write!(f, "placement epoch overflow for actor '{actor_id}'"),
            Self::SequenceOverflow { actor_id } => write!(f, "sequence counter overflow for actor '{actor_id}'"),
            Self::ModuleDigestMismatch { .. }
            | Self::PortableSnapshotInvalid { .. }
            | Self::StaleSnapshotSequence { .. }
            | Self::SnapshotIntegrityMismatch { .. } => self.fmt_snapshot_error(f),
            Self::InvalidActorUri { uri, reason } => write!(f, "invalid actor URI '{uri}': {reason}"),
            Self::UncommittedAdvisoryPlacement { actor_uri, reason } => {
                write!(f, "uncommitted advisory placement denied for '{actor_uri}': {reason}")
            }
            Self::CommittedMembershipEpochRequired => {
                f.write_str("Raft-committed membership epoch is required before location-transparent routing")
            }
            Self::InvalidCommittedEpoch { reason } => {
                write!(f, "invalid Raft-committed membership epoch: {reason}")
            }
            Self::StaleIncarnationFence { .. }
            | Self::DedupPayloadConflict { .. }
            | Self::UncertainPostEffectPending { .. }
            | Self::ForwardTransportRejected { .. } => self.fmt_routing_error(f),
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

impl ClusterRouterError {
    fn fmt_lease_error(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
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
            _ => Ok(()),
        }
    }

    fn fmt_snapshot_error(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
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
            Self::SnapshotIntegrityMismatch {
                actor_uri,
                expected_ref,
                actual_ref,
            } => write!(
                f,
                "durable snapshot integrity mismatch for '{actor_uri}': expected {expected_ref}, actual {actual_ref}"
            ),
            _ => Ok(()),
        }
    }

    fn fmt_routing_error(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StaleIncarnationFence {
                actor_uri,
                node_id,
                expected_epoch,
                expected_incarnation,
                actual_epoch,
                actual_incarnation,
            } => write!(
                f,
                "stale incarnation fence for '{actor_uri}' on '{node_id}': expected ({expected_epoch}, {expected_incarnation}), got ({actual_epoch}, {actual_incarnation})"
            ),
            Self::DedupPayloadConflict {
                actor_uri,
                logical_request_id,
                committed_payload_ref,
                incoming_payload_ref,
            } => write!(
                f,
                "deduplication payload conflict for '{actor_uri}' request '{logical_request_id}': committed {committed_payload_ref} != incoming {incoming_payload_ref}"
            ),
            Self::UncertainPostEffectPending {
                actor_uri,
                logical_request_id,
                effect_ref,
            } => write!(
                f,
                "uncertain post-effect pending for '{actor_uri}' request '{logical_request_id}' (effect={effect_ref}); automatic replay refused"
            ),
            Self::ForwardTransportRejected {
                caller_node,
                target_node,
                reason,
            } => write!(f, "remote forward '{caller_node}' -> '{target_node}' rejected: {reason}"),
            _ => Ok(()),
        }
    }
}

impl std::error::Error for ClusterRouterError {}
