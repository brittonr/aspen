//! Strict post-submission uncertainty & durable-commit outcome classification for
//! `PooledTransferDriver`.
//!
//! Enforces three non-negotiable laws:
//! 1. A post-transfer Bao-verified durable commit receipt establishes `Delivered` repair and MUST
//!    NEVER be downgraded by a subsequent stream interruption.
//! 2. `NotDelivered` is permitted ONLY on proven pre-effect failure
//!    (`SubmissionProgress::PreSubmit`).
//! 3. Any missing or unverified terminal outcome after possible submission or consumption
//!    (including a bare transport ACK without durable commit, or a lost final ACK after receiver
//!    commit) classifies strictly as `Uncertain` requiring durable reconciliation.

// r[impl molten.content_replication.live_pooled_mesh_transfer]

/// Live authenticated peer binding backed by an open handle-rooted durable blob store.
#[derive(Clone)]
pub struct PooledPeerBinding {
    pub peer_id: String,
    pub fault_domain: String,
    pub endpoint_addr: iroh::EndpointAddr,
    pub store: std::sync::Arc<crate::blocks::PersistentBlobStore>,
}

/// Initialization parameters for [`super::adapter::PooledTransferDriver`].
pub struct PooledTransferConfig {
    pub manifest: molten_core::content_replication::Manifest,
    pub peers: Vec<PooledPeerBinding>,
    pub client_endpoint: iroh::Endpoint,
    pub runtime: tokio::runtime::Handle,
    pub max_blob_bytes: usize,
    pub timeout: std::time::Duration,
}

/// Audit record retained for every transfer attempt evaluated by
/// [`super::adapter::PooledTransferDriver`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PooledTransferRecord {
    pub operation_id: String,
    pub content_ref: String,
    pub source_peer: String,
    pub target_peer: String,
    pub classification: TransferVerdict,
    pub evidence_ref: String,
}

/// Post-transfer Bao-verified durable commit proof emitted after receiver persistence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableCommitReceipt {
    pub operation_id: String,
    pub content_ref: String,
    pub target_peer: String,
    pub durable_commit_ref: String,
    pub byte_len: u64,
    pub is_bao_verified: bool,
}

impl DurableCommitReceipt {
    /// Whether this receipt cryptographically binds a non-empty, Bao-verified durable commit.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.is_bao_verified
            && self.byte_len > 0
            && !self.operation_id.is_empty()
            && !self.target_peer.is_empty()
            && crate::blocks::validate_blob_ref(&self.content_ref).is_ok()
            && crate::blocks::validate_blob_ref(&self.durable_commit_ref).is_ok()
    }
}

/// Complete terminal evidence observed for one live mesh replication transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferTerminalInput {
    pub pending: molten_core::fabric_transport::PendingFrameSubmission,
    pub ack_observation: molten_core::fabric_transport::FrameAckObservation,
    pub durable_commit_receipt: Option<DurableCommitReceipt>,
    pub has_stream_interruption_after_receipt: bool,
}

/// Normalized replication transfer verdict binding transport ACK and durable commit evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferVerdict {
    pub delivery_outcome: molten_core::fabric_transport::DeliveryOutcome,
    pub retry_disposition: molten_core::fabric_transport::RetryDisposition,
    pub is_durable_repair_verified: bool,
    pub requires_durable_reconciliation: bool,
    pub compact_ack_verdict: Option<molten_core::fabric_transport::CompactAckVerdict>,
    pub diagnostic: &'static str,
}

/// Normalize one live mesh transfer outcome according to Aspen's strict uncertainty law.
#[must_use]
pub fn evaluate_pooled_transfer(input: &TransferTerminalInput) -> TransferVerdict {
    // Law 1: A valid post-transfer Bao-verified durable commit receipt establishes Delivered
    // repair and MUST NEVER be downgraded by a later stream drop or transport anomaly.
    if let Some(receipt) = &input.durable_commit_receipt
        && receipt.is_valid()
    {
        debug_assert!(receipt.is_valid());
        let ack_verdict = molten_core::fabric_transport::classify_compact_ack(&input.pending, &input.ack_observation);
        let diagnostic = if input.has_stream_interruption_after_receipt {
            "durable-commit-receipt-preserved-across-post-commit-stream-drop"
        } else {
            "durable-commit-receipt-verified"
        };
        return TransferVerdict {
            delivery_outcome: molten_core::fabric_transport::DeliveryOutcome::Delivered,
            retry_disposition: molten_core::fabric_transport::RetryDisposition::NotApplicable,
            is_durable_repair_verified: true,
            requires_durable_reconciliation: false,
            compact_ack_verdict: Some(ack_verdict),
            diagnostic,
        };
    }

    let ack_verdict = molten_core::fabric_transport::classify_compact_ack(&input.pending, &input.ack_observation);

    // Law 2: NotDelivered is permitted ONLY on proven pre-effect failure before submission.
    if input.pending.progress == molten_core::fabric_transport::SubmissionProgress::PreSubmit {
        return match ack_verdict.outcome {
            molten_core::fabric_transport::DeliveryOutcome::NotDelivered => TransferVerdict {
                delivery_outcome: molten_core::fabric_transport::DeliveryOutcome::NotDelivered,
                retry_disposition: molten_core::fabric_transport::RetryDisposition::HigherLevelPolicyRequired,
                is_durable_repair_verified: false,
                requires_durable_reconciliation: false,
                compact_ack_verdict: Some(ack_verdict),
                diagnostic: "proven-pre-effect-failure-before-submission",
            },
            molten_core::fabric_transport::DeliveryOutcome::Delivered
            | molten_core::fabric_transport::DeliveryOutcome::Uncertain
            | molten_core::fabric_transport::DeliveryOutcome::NotAttempted
            | molten_core::fabric_transport::DeliveryOutcome::Pending => TransferVerdict {
                delivery_outcome: molten_core::fabric_transport::DeliveryOutcome::Uncertain,
                retry_disposition: molten_core::fabric_transport::RetryDisposition::UnsafeWithoutReconciliation,
                is_durable_repair_verified: false,
                requires_durable_reconciliation: true,
                compact_ack_verdict: Some(ack_verdict),
                diagnostic: "unexpected-pre-submit-signal-classified-uncertain",
            },
        };
    }

    // Law 3: After possible submission or consumption, a bare transport ACK proves ONLY
    // `AckBoundaryClaim::TransportWriteOnly` (NOT durable repair), and any absent/unverified
    // terminal outcome classifies strictly as `Uncertain` requiring durable reconciliation.
    let diagnostic = match ack_verdict.boundary {
        Some(claim) if !claim.is_durable_application_commit() => {
            "transport-ack-without-durable-commit-classified-uncertain"
        }
        Some(_) | None => "missing-or-unverified-post-submission-outcome-classified-uncertain",
    };
    debug_assert_ne!(input.pending.progress, molten_core::fabric_transport::SubmissionProgress::PreSubmit);
    TransferVerdict {
        delivery_outcome: molten_core::fabric_transport::DeliveryOutcome::Uncertain,
        retry_disposition: molten_core::fabric_transport::RetryDisposition::UnsafeWithoutReconciliation,
        is_durable_repair_verified: false,
        requires_durable_reconciliation: true,
        compact_ack_verdict: Some(ack_verdict),
        diagnostic,
    }
}

/// Operation, content, and target peer bound into a live transfer verdict evidence ref.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerdictSubject<'a> {
    pub operation_id: &'a str,
    pub content_ref: &'a str,
    pub target_peer: &'a str,
}

/// Deterministic canonical evidence reference binding one live transfer classification.
#[must_use]
pub fn verdict_evidence_ref(subject: VerdictSubject<'_>, classification: &TransferVerdict) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"onixresearch.molten.content-replication.live-mesh-verdict.v1\0");
    hasher.update(subject.operation_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(subject.content_ref.as_bytes());
    hasher.update(b"\0");
    hasher.update(subject.target_peer.as_bytes());
    hasher.update(b"\0");
    hasher.update(classification.diagnostic.as_bytes());
    crate::codec::content_ref_from_blake3_hash(hasher.finalize())
}
