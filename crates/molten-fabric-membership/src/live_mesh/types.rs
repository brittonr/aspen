//! Core types separating strictly non-authoritative advisory probes from Raft-committed
//! authoritative membership and placement epochs.
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

use std::collections::BTreeSet;

use molten_transport_fabric::fabric::FabricPortError;

use crate::CapacityReservation;
use crate::FailureDetectorProfile;
use crate::FailureObservation;
use crate::FailureObservationClass;
use crate::MembershipView;
use crate::NodeDescriptor;
use crate::PlacementOutcome;

/// Type-level witness proving an [`AdvisoryProbeObservation`] never confers membership or
/// placement authority on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvisoryAuthorityClaim {
    NonAuthoritativeAdvisoryOnly,
}

impl AdvisoryAuthorityClaim {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NonAuthoritativeAdvisoryOnly => "non-authoritative-advisory-only",
        }
    }
}

/// Authenticated peer liveness or lifecycle probe kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerProbeKind {
    Heartbeat,
    JoinIntent { descriptor: NodeDescriptor },
    DrainIntent,
    SuspectPeer { target_node_id: String },
}

impl PeerProbeKind {
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Heartbeat => "heartbeat",
            Self::JoinIntent { .. } => "join-intent",
            Self::DrainIntent => "drain-intent",
            Self::SuspectPeer { .. } => "suspect-peer",
        }
    }
}

/// Authenticated peer probe frame received from Iroh peer liveness/gossip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedPeerProbe {
    pub sender_node_id: String,
    pub cluster_scope: String,
    pub membership_epoch_hint: u64,
    pub observed_at_ticks: u64,
    pub kind: PeerProbeKind,
    pub credential_ref: String,
    pub auth_tag: String,
}

/// Strictly advisory liveness observation derived from authenticated probes or local missed-probe
/// suspicion windows. Confers ZERO membership or placement authority until committed in Raft.
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvisoryProbeObservation {
    pub subject_node_id: String,
    pub reporter_node_id: String,
    pub class: FailureObservationClass,
    pub observed_at_ticks: u64,
    pub valid_until_ticks: u64,
    pub supporting_event_refs: Vec<String>,
    pub authority_claim: AdvisoryAuthorityClaim,
    pub committed_in_raft: bool,
}

/// Deterministic kind of Raft-committed membership/placement epoch transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EpochTransitionKind {
    MarkUnavailable {
        subject_node_id: String,
        supporting_event_refs: Vec<String>,
    },
    MarkRecovered {
        subject_node_id: String,
        supporting_event_refs: Vec<String>,
    },
    AdmitJoin {
        descriptor: NodeDescriptor,
        eligibility_ref: String,
    },
    MarkDraining {
        subject_node_id: String,
        supporting_event_refs: Vec<String>,
    },
}

/// Uncommitted deterministic proposal generated from advisory liveness observations.
/// MUST be committed through Raft (producing a [`RaftEpochCommitProof`]) before taking effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpochTransitionProposal {
    pub proposal_digest_ref: String,
    pub base_membership_epoch: u64,
    pub target_membership_epoch: u64,
    pub target_placement_epoch: u64,
    pub observed_at_ticks: u64,
    pub kind: EpochTransitionKind,
}

/// Proof that a Raft consensus group committed an `(membership_epoch, placement_epoch)` transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaftEpochCommitProof {
    pub raft_term: u64,
    pub raft_log_index: u64,
    pub raft_commit_receipt_ref: String,
    pub fencing_token: u64,
    pub membership_epoch: u64,
    pub placement_epoch: u64,
    pub proposal_digest_ref: String,
}

/// Raft-committed authoritative membership and placement epoch.
/// Only this state confers membership or placement authority inside
/// [`super::MeshMembershipProvider`].
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoritativeMembershipEpoch {
    pub membership_epoch: u64,
    pub placement_epoch: u64,
    pub commit_proof: RaftEpochCommitProof,
    pub view: MembershipView,
    pub descriptors: Vec<NodeDescriptor>,
    pub committed_failure_observations: Vec<FailureObservation>,
    pub reservations: Vec<CapacityReservation>,
    pub drained_nodes: BTreeSet<String>,
    pub observed_now_ticks: u64,
    pub epoch_digest_ref: String,
}

/// Bounded liveness suspicion and failure window configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LivenessWindowConfig {
    pub suspect_after_ticks: u64,
    pub unavailable_after_ticks: u64,
    pub observation_ttl_ticks: u64,
    pub detector_profile: FailureDetectorProfile,
}

/// Placement authority decision bound strictly to a Raft-committed
/// [`AuthoritativeMembershipEpoch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementAuthorityDecision {
    pub membership_epoch: u64,
    pub placement_epoch: u64,
    pub raft_term: u64,
    pub raft_log_index: u64,
    pub epoch_digest_ref: String,
    pub outcome: PlacementOutcome,
}

/// Typed fail-closed errors returned by [`super::MeshMembershipProvider`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveMeshError {
    UnauthenticatedProbe {
        sender_node_id: String,
        reason: String,
    },
    RevokedPeer {
        sender_node_id: String,
    },
    ScopeMismatch {
        expected: String,
        actual: String,
    },
    UncommittedAdvisoryObservation {
        subject_node_id: String,
        reason: String,
    },
    NonMonotonicEpoch {
        current_membership_epoch: u64,
        presented_membership_epoch: u64,
    },
    InvalidCommitProof {
        reason: String,
    },
    InvalidLivenessConfig {
        reason: String,
    },
    InvalidPlacementInput {
        reason: String,
    },
    UnknownPeer {
        node_id: String,
    },
}

impl std::fmt::Display for LiveMeshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnauthenticatedProbe { sender_node_id, reason } => {
                write!(f, "unauthenticated peer probe from `{sender_node_id}` denied: {reason}")
            }
            Self::RevokedPeer { sender_node_id } => {
                write!(f, "revoked peer `{sender_node_id}` probe denied fail-closed")
            }
            Self::ScopeMismatch { expected, actual } => {
                write!(f, "probe cluster scope mismatch: expected `{expected}`, got `{actual}`")
            }
            Self::UncommittedAdvisoryObservation {
                subject_node_id,
                reason,
            } => write!(
                f,
                "uncommitted advisory observation for `{subject_node_id}` cannot confer placement authority: {reason}"
            ),
            Self::NonMonotonicEpoch {
                current_membership_epoch,
                presented_membership_epoch,
            } => write!(
                f,
                "membership epoch must match/advance monotonically (current={current_membership_epoch}, presented={presented_membership_epoch})"
            ),
            Self::InvalidCommitProof { reason } => write!(f, "invalid Raft epoch commit proof: {reason}"),
            Self::InvalidLivenessConfig { reason } => write!(f, "invalid liveness window config: {reason}"),
            Self::InvalidPlacementInput { reason } => write!(f, "invalid placement input: {reason}"),
            Self::UnknownPeer { node_id } => write!(f, "unknown peer `{node_id}`"),
        }
    }
}

impl std::error::Error for LiveMeshError {}

impl From<LiveMeshError> for FabricPortError {
    fn from(err: LiveMeshError) -> Self {
        Self::malformed(err.to_string())
    }
}
