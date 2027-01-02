//! Terminal-evidence construction and test fault mapping for `PooledTransferDriver`.

// r[impl molten.content_replication.live_pooled_mesh_transfer]

use super::classification::*;

#[derive(Clone, Copy)]
pub(super) struct SubmissionCoord {
    pub(super) stream_id_raw: u64,
    pub(super) sequence_raw: u64,
}

pub(super) fn make_pending_submission(
    coord: SubmissionCoord,
    content_ref: &str,
) -> crate::failures::Result<molten_core::fabric_transport::PendingFrameSubmission> {
    let stream_id = molten_core::fabric_transport::MeshStreamId::new(coord.stream_id_raw)
        .map_err(|issue| crate::failures::Failure::invalid_harness(format!("invalid mesh stream id: {issue:?}")))?;
    let sequence = molten_core::fabric_transport::MeshFrameSequence::new(coord.sequence_raw);
    let payload_blake3 = molten_core::fabric_transport::AckDigest::from_blake3_ref(content_ref)
        .map_err(|issue| crate::failures::Failure::invalid_harness(format!("invalid content_ref digest: {issue:?}")))?;
    Ok(molten_core::fabric_transport::PendingFrameSubmission {
        stream_id,
        sequence,
        payload_blake3,
        progress: molten_core::fabric_transport::SubmissionProgress::PreSubmit,
    })
}

pub(super) struct VerifiedEnvelopeInput<'a> {
    pub(super) action: &'a molten_core::content_replication::Action,
    pub(super) source_peer: &'a str,
    pub(super) manifest_ref: String,
    pub(super) transfer_ref: String,
    pub(super) transport_verification_ref: String,
    pub(super) epochs: (u64, u64, u64),
}

pub(super) fn build_verified_envelope(input: VerifiedEnvelopeInput<'_>) -> super::super::TransferEnvelope {
    let (generation, membership_epoch, placement_epoch) = input.epochs;
    super::super::TransferEnvelope {
        transfer_ref: input.transfer_ref,
        transport_verification_ref: input.transport_verification_ref,
        operation_id: input.action.operation_id.clone(),
        content_ref: input.action.content_ref.clone(),
        manifest_ref: input.manifest_ref,
        source_peer: input.source_peer.to_owned(),
        target_peer: input.action.target_peer.clone(),
        generation,
        membership_epoch,
        placement_epoch,
        encoded_bytes: input.action.encoded_bytes,
        protected: input.action.preserve_protected_form,
    }
}

/// Planted test-only faults verifying strict pre-effect vs post-submission uncertainty laws.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PooledTransferFault {
    /// Fail before opening a stream or submitting any frame -> `NotDelivered`.
    PreDialAdmissionDenied,
    /// Receiver durably commits Bao-verified blob, then final ACK is dropped -> `Uncertain`.
    DropFinalAckAfterReceiverCommit,
    /// Matching compact transport ACK arrives without a durable commit receipt -> `Uncertain`.
    TransportAckOnlyWithoutDurableCommit,
    /// Stream drops AFTER caller already holds a verified durable commit receipt -> `Delivered`.
    DropStreamAfterVerifiedCommitReceipt,
}

#[cfg(test)]
pub(super) fn assemble_outcome_input(
    action: &molten_core::content_replication::Action,
    submitted: molten_core::fabric_transport::PendingFrameSubmission,
    fetch_result: std::result::Result<
        crate::content_store_adapter::DurableBlobFetchReceipt,
        crate::content_store_adapter::BlobTransferError,
    >,
    fault: Option<PooledTransferFault>,
) -> TransferTerminalInput {
    match fetch_result {
        Ok(fetch_receipt) => {
            let matching_ack = molten_core::fabric_transport::CompactFrameAck {
                stream_id: submitted.stream_id,
                sequence: submitted.sequence,
                payload_blake3: submitted.payload_blake3,
            };
            let durable_receipt = DurableCommitReceipt {
                operation_id: action.operation_id.clone(),
                content_ref: fetch_receipt.blob_ref,
                target_peer: action.target_peer.clone(),
                durable_commit_ref: fetch_receipt.durable_commit_ref,
                byte_len: fetch_receipt.byte_len,
                is_bao_verified: true,
            };
            match fault {
                Some(PooledTransferFault::DropFinalAckAfterReceiverCommit) => TransferTerminalInput {
                    pending: submitted,
                    ack_observation: molten_core::fabric_transport::FrameAckObservation::AckTimedOut,
                    durable_commit_receipt: None,
                    has_stream_interruption_after_receipt: false,
                },
                Some(PooledTransferFault::TransportAckOnlyWithoutDurableCommit) => TransferTerminalInput {
                    pending: submitted,
                    ack_observation: molten_core::fabric_transport::FrameAckObservation::AckReceived(matching_ack),
                    durable_commit_receipt: None,
                    has_stream_interruption_after_receipt: false,
                },
                Some(PooledTransferFault::DropStreamAfterVerifiedCommitReceipt) => TransferTerminalInput {
                    pending: submitted,
                    ack_observation: molten_core::fabric_transport::FrameAckObservation::StreamReset,
                    durable_commit_receipt: Some(durable_receipt),
                    has_stream_interruption_after_receipt: true,
                },
                Some(PooledTransferFault::PreDialAdmissionDenied) | None => TransferTerminalInput {
                    pending: submitted,
                    ack_observation: molten_core::fabric_transport::FrameAckObservation::AckReceived(matching_ack),
                    durable_commit_receipt: Some(durable_receipt),
                    has_stream_interruption_after_receipt: false,
                },
            }
        }
        Err(error) => TransferTerminalInput {
            pending: submitted,
            ack_observation: map_transfer_error_to_ack_observation(&error),
            durable_commit_receipt: None,
            has_stream_interruption_after_receipt: false,
        },
    }
}

#[cfg(not(test))]
pub(super) fn assemble_outcome_input(
    action: &molten_core::content_replication::Action,
    submitted: molten_core::fabric_transport::PendingFrameSubmission,
    fetch_result: std::result::Result<
        crate::content_store_adapter::DurableBlobFetchReceipt,
        crate::content_store_adapter::BlobTransferError,
    >,
    _fault: Option<()>,
) -> TransferTerminalInput {
    match fetch_result {
        Ok(fetch_receipt) => TransferTerminalInput {
            pending: submitted,
            ack_observation: molten_core::fabric_transport::FrameAckObservation::AckReceived(
                molten_core::fabric_transport::CompactFrameAck {
                    stream_id: submitted.stream_id,
                    sequence: submitted.sequence,
                    payload_blake3: submitted.payload_blake3,
                },
            ),
            durable_commit_receipt: Some(DurableCommitReceipt {
                operation_id: action.operation_id.clone(),
                content_ref: fetch_receipt.blob_ref,
                target_peer: action.target_peer.clone(),
                durable_commit_ref: fetch_receipt.durable_commit_ref,
                byte_len: fetch_receipt.byte_len,
                is_bao_verified: true,
            }),
            has_stream_interruption_after_receipt: false,
        },
        Err(error) => TransferTerminalInput {
            pending: submitted,
            ack_observation: map_transfer_error_to_ack_observation(&error),
            durable_commit_receipt: None,
            has_stream_interruption_after_receipt: false,
        },
    }
}

const fn map_transfer_error_to_ack_observation(
    error: &crate::content_store_adapter::BlobTransferError,
) -> molten_core::fabric_transport::FrameAckObservation {
    match error {
        crate::content_store_adapter::BlobTransferError::Timeout => {
            molten_core::fabric_transport::FrameAckObservation::AckTimedOut
        }
        crate::content_store_adapter::BlobTransferError::PermissionDenied => {
            molten_core::fabric_transport::FrameAckObservation::PeerRevokedMidFlight
        }
        crate::content_store_adapter::BlobTransferError::DirectPathRequired
        | crate::content_store_adapter::BlobTransferError::IntegrityViolation(_)
        | crate::content_store_adapter::BlobTransferError::BoundExceeded { .. }
        | crate::content_store_adapter::BlobTransferError::InvalidRequest(_) => {
            molten_core::fabric_transport::FrameAckObservation::StreamReset
        }
        crate::content_store_adapter::BlobTransferError::Disconnected(_)
        | crate::content_store_adapter::BlobTransferError::StorageFailure(_) => {
            molten_core::fabric_transport::FrameAckObservation::ConnectionClosed
        }
    }
}
