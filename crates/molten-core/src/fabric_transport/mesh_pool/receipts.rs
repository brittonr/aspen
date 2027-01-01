//! Compact `(stream_id, sequence, payload_blake3)` ACK uncertainty, sibling
//! cancellation isolation, and unidirectional non-quorum heartbeat laws.

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactFrameAck {
    pub stream_id: MeshStreamId,
    pub sequence: MeshFrameSequence,
    pub payload_blake3: AckDigest,
}

/// Boundary proven by a matching compact ACK: strictly transport/socket write,
/// never durable application commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum AckBoundaryClaim {
    TransportWriteOnly,
}

impl AckBoundaryClaim {
    pub const fn is_durable_application_commit(self) -> bool {
        match self {
            Self::TransportWriteOnly => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SubmissionProgress {
    PreSubmit,
    OpenStarted,
    Submitted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingFrameSubmission {
    pub stream_id: MeshStreamId,
    pub sequence: MeshFrameSequence,
    pub payload_blake3: AckDigest,
    pub progress: SubmissionProgress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FrameAckObservation {
    AckReceived(CompactFrameAck),
    AckTimedOut,
    StreamReset,
    StreamCancelled,
    ConnectionClosed,
    PeerRevokedMidFlight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AckAnomaly {
    AbsentAck,
    WrongStreamId,
    WrongSequence,
    DigestMismatch,
    UnexpectedAckBeforeSubmit,
    CancelledAfterPossibleSubmission,
    RevokedAfterPossibleSubmission,
    ConnectionLostAfterSubmission,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactAckVerdict {
    pub outcome: crate::fabric_transport::DeliveryOutcome,
    pub retry: crate::fabric_transport::RetryDisposition,
    pub boundary: Option<AckBoundaryClaim>,
    pub anomaly: Option<AckAnomaly>,
}

/// Enforces Aspen's strict post-submission uncertainty law:
/// - `NotDelivered` is permitted ONLY when `SubmissionProgress::PreSubmit`.
/// - After `OpenStarted` or `Submitted`, ANY absent ACK, wrong-stream ACK, wrong-sequence ACK,
///   mismatched `payload_blake3`, cancellation, reset, disconnect, or mid-flight revocation
///   classifies strictly as `Uncertain`.
/// - A matching compact ACK proves only `AckBoundaryClaim::TransportWriteOnly`.
pub fn classify_compact_ack(pending: &PendingFrameSubmission, observation: &FrameAckObservation) -> CompactAckVerdict {
    match pending.progress {
        SubmissionProgress::PreSubmit => match observation {
            FrameAckObservation::AckReceived(_) => uncertain_verdict(AckAnomaly::UnexpectedAckBeforeSubmit),
            FrameAckObservation::AckTimedOut
            | FrameAckObservation::StreamReset
            | FrameAckObservation::StreamCancelled
            | FrameAckObservation::ConnectionClosed
            | FrameAckObservation::PeerRevokedMidFlight => CompactAckVerdict {
                outcome: crate::fabric_transport::DeliveryOutcome::NotDelivered,
                retry: crate::fabric_transport::RetryDisposition::HigherLevelPolicyRequired,
                boundary: None,
                anomaly: None,
            },
        },
        SubmissionProgress::OpenStarted => match observation {
            FrameAckObservation::AckReceived(_) => uncertain_verdict(AckAnomaly::UnexpectedAckBeforeSubmit),
            FrameAckObservation::AckTimedOut => uncertain_verdict(AckAnomaly::AbsentAck),
            FrameAckObservation::StreamReset | FrameAckObservation::ConnectionClosed => {
                uncertain_verdict(AckAnomaly::ConnectionLostAfterSubmission)
            }
            FrameAckObservation::StreamCancelled => uncertain_verdict(AckAnomaly::CancelledAfterPossibleSubmission),
            FrameAckObservation::PeerRevokedMidFlight => uncertain_verdict(AckAnomaly::RevokedAfterPossibleSubmission),
        },
        SubmissionProgress::Submitted => match observation {
            FrameAckObservation::AckReceived(ack) => classify_received_ack(pending, ack),
            FrameAckObservation::AckTimedOut => uncertain_verdict(AckAnomaly::AbsentAck),
            FrameAckObservation::StreamReset | FrameAckObservation::ConnectionClosed => {
                uncertain_verdict(AckAnomaly::ConnectionLostAfterSubmission)
            }
            FrameAckObservation::StreamCancelled => uncertain_verdict(AckAnomaly::CancelledAfterPossibleSubmission),
            FrameAckObservation::PeerRevokedMidFlight => uncertain_verdict(AckAnomaly::RevokedAfterPossibleSubmission),
        },
    }
}

fn classify_received_ack(pending: &PendingFrameSubmission, ack: &CompactFrameAck) -> CompactAckVerdict {
    if ack.stream_id != pending.stream_id {
        return uncertain_verdict(AckAnomaly::WrongStreamId);
    }
    if ack.sequence != pending.sequence {
        return uncertain_verdict(AckAnomaly::WrongSequence);
    }
    if ack.payload_blake3 != pending.payload_blake3 {
        return uncertain_verdict(AckAnomaly::DigestMismatch);
    }
    CompactAckVerdict {
        outcome: crate::fabric_transport::DeliveryOutcome::Delivered,
        retry: crate::fabric_transport::RetryDisposition::NotApplicable,
        boundary: Some(AckBoundaryClaim::TransportWriteOnly),
        anomaly: None,
    }
}

const fn uncertain_verdict(anomaly: AckAnomaly) -> CompactAckVerdict {
    CompactAckVerdict {
        outcome: crate::fabric_transport::DeliveryOutcome::Uncertain,
        retry: crate::fabric_transport::RetryDisposition::UnsafeWithoutReconciliation,
        boundary: None,
        anomaly: Some(anomaly),
    }
}

/// Pure per-stream tracker guaranteeing sibling-stream cancellation isolation:
/// terminating or cancelling one stream resolves ONLY that stream's verdict and
/// preserves every healthy sibling stream untouched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiplexAckTracker {
    pub max_inflight_frames: InflightFrameLimit,
    pub pending: alloc::collections::BTreeMap<MeshStreamId, PendingFrameSubmission>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiplexResolveOutcome {
    pub next_tracker: MultiplexAckTracker,
    pub verdict: CompactAckVerdict,
}

impl MultiplexAckTracker {
    pub const fn new(max_inflight_frames: InflightFrameLimit) -> Self {
        Self {
            max_inflight_frames,
            pending: alloc::collections::BTreeMap::new(),
        }
    }

    pub fn pending_count(&self) -> Result<u32, MeshPoolIssue> {
        u32::try_from(self.pending.len()).map_err(|_| MeshPoolIssue::CounterOverflow)
    }
}

pub fn register_pending_frame(
    tracker: &MultiplexAckTracker,
    submission: PendingFrameSubmission,
) -> Result<MultiplexAckTracker, MeshPoolIssue> {
    if tracker.pending.contains_key(&submission.stream_id) {
        return Err(MeshPoolIssue::DuplicatePendingStream);
    }
    if tracker.pending_count()? >= tracker.max_inflight_frames.get() {
        return Err(MeshPoolIssue::InflightTrackerCapacityExhausted);
    }
    let mut next_tracker = tracker.clone();
    next_tracker.pending.insert(submission.stream_id, submission);
    Ok(next_tracker)
}

pub fn advance_submission_progress(
    tracker: &MultiplexAckTracker,
    stream_id: MeshStreamId,
    next_progress: SubmissionProgress,
) -> Result<MultiplexAckTracker, MeshPoolIssue> {
    let mut next_tracker = tracker.clone();
    let entry = next_tracker.pending.get_mut(&stream_id).ok_or(MeshPoolIssue::UnknownPendingStream)?;
    entry.progress = match (entry.progress, next_progress) {
        (SubmissionProgress::PreSubmit, SubmissionProgress::PreSubmit) => SubmissionProgress::PreSubmit,
        (SubmissionProgress::PreSubmit, SubmissionProgress::OpenStarted) => SubmissionProgress::OpenStarted,
        (SubmissionProgress::PreSubmit, SubmissionProgress::Submitted) => SubmissionProgress::Submitted,
        (SubmissionProgress::OpenStarted, SubmissionProgress::PreSubmit | SubmissionProgress::OpenStarted) => {
            SubmissionProgress::OpenStarted
        }
        (SubmissionProgress::OpenStarted, SubmissionProgress::Submitted) => SubmissionProgress::Submitted,
        (
            SubmissionProgress::Submitted,
            SubmissionProgress::PreSubmit | SubmissionProgress::OpenStarted | SubmissionProgress::Submitted,
        ) => SubmissionProgress::Submitted,
    };
    Ok(next_tracker)
}

pub fn resolve_stream_observation(
    tracker: &MultiplexAckTracker,
    stream_id: MeshStreamId,
    observation: &FrameAckObservation,
) -> Result<MultiplexResolveOutcome, MeshPoolIssue> {
    let mut next_tracker = tracker.clone();
    let pending = next_tracker.pending.remove(&stream_id).ok_or(MeshPoolIssue::UnknownPendingStream)?;
    let verdict = classify_compact_ack(&pending, observation);
    Ok(MultiplexResolveOutcome { next_tracker, verdict })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeartbeatLivenessFrame {
    pub sender: MeshEndpointId,
    pub generation: MeshGeneration,
    pub sequence: MeshFrameSequence,
    pub sent_at_ms: MeshTickMs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsensusQuorumRole {
    RaftVote,
    RaftAppendEntries,
    RaftInstallSnapshot,
    ReadIndexProbe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum QuorumCreditVerdict {
    ProhibitedAdvisoryOnly,
    EligiblePendingExplicitConsensusReply,
}

impl QuorumCreditVerdict {
    pub const fn is_quorum_ack_credit(self) -> bool {
        match self {
            Self::ProhibitedAdvisoryOnly => false,
            Self::EligiblePendingExplicitConsensusReply => false,
        }
    }

    pub const fn can_carry_consensus_reply(self) -> bool {
        match self {
            Self::ProhibitedAdvisoryOnly => false,
            Self::EligiblePendingExplicitConsensusReply => true,
        }
    }
}

/// Unidirectional heartbeat streams are strictly advisory liveness signals and
/// MUST NEVER count as Raft vote, append, snapshot, or read-probe quorum ACKs.
pub const fn evaluate_stream_quorum_eligibility(
    stream_kind: MeshStreamKind,
    role: ConsensusQuorumRole,
) -> QuorumCreditVerdict {
    match (stream_kind, role) {
        (
            MeshStreamKind::UnidirectionalHeartbeat,
            ConsensusQuorumRole::RaftVote
            | ConsensusQuorumRole::RaftAppendEntries
            | ConsensusQuorumRole::RaftInstallSnapshot
            | ConsensusQuorumRole::ReadIndexProbe,
        ) => QuorumCreditVerdict::ProhibitedAdvisoryOnly,
        (
            MeshStreamKind::BidirectionalRequest,
            ConsensusQuorumRole::RaftVote
            | ConsensusQuorumRole::RaftAppendEntries
            | ConsensusQuorumRole::RaftInstallSnapshot
            | ConsensusQuorumRole::ReadIndexProbe,
        ) => QuorumCreditVerdict::EligiblePendingExplicitConsensusReply,
    }
}
