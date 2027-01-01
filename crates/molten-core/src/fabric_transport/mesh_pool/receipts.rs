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
