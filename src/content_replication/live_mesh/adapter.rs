//! `PooledTransferDriver` and `PooledStorePort` bridging handle-rooted durable
//! `/iroh-bytes/4` blob streaming and compact ACK uncertainty classification into
//! `content_replication`.

// r[impl molten.content_replication.live_pooled_mesh_transfer]

use super::super::*;
use super::classification::*;
use super::reconcile::*;
use super::terminal::*;

/// Live `content_replication::TransportPort` executing deficit repairs over handle-rooted
/// durable `/iroh-bytes/4` streaming with strict post-submission uncertainty enforcement.
pub struct PooledTransferDriver {
    runtime: tokio::runtime::Handle,
    client_endpoint: iroh::Endpoint,
    manifest_refs: std::collections::BTreeMap<String, String>,
    peers: std::collections::BTreeMap<String, PooledPeerBinding>,
    generation: u64,
    membership_epoch: u64,
    placement_epoch: u64,
    max_blob_bytes: usize,
    timeout: std::time::Duration,
    next_stream_id: u64,
    next_sequence: u64,
    wire_transfer_attempts: u64,
    reconciliation: DurableReconciliationLedger,
    records: Vec<PooledTransferRecord>,
    #[cfg(test)]
    next_fault: Option<PooledTransferFault>,
}

impl PooledTransferDriver {
    /// Construct a validated live transfer adapter bound to `config.manifest` and live peers.
    pub fn open(config: PooledTransferConfig) -> crate::failures::Result<Self> {
        if config.max_blob_bytes == 0 || config.max_blob_bytes > crate::blocks::DEFAULT_MAX_BLOB_BYTES {
            return Err(crate::failures::Failure::invalid_harness(
                "live mesh transfer max_blob_bytes outside admitted bound",
            ));
        }
        let mut peers = std::collections::BTreeMap::new();
        for peer in config.peers {
            if peer.peer_id.is_empty() || peer.fault_domain.is_empty() {
                return Err(crate::failures::Failure::invalid_harness(
                    "live mesh peer binding requires non-empty peer_id and fault_domain",
                ));
            }
            if peers.insert(peer.peer_id.clone(), peer).is_some() {
                return Err(crate::failures::Failure::invalid_harness("duplicate peer_id in PooledTransferDriver"));
            }
        }
        let manifest_refs = config
            .manifest
            .contents
            .iter()
            .map(|rule| (rule.content_ref.clone(), rule.manifest_ref.clone()))
            .collect();
        debug_assert!(config.max_blob_bytes > 0);
        debug_assert!(config.max_blob_bytes <= crate::blocks::DEFAULT_MAX_BLOB_BYTES);
        Ok(Self {
            runtime: config.runtime,
            client_endpoint: config.client_endpoint,
            manifest_refs,
            peers,
            generation: config.manifest.generation,
            membership_epoch: config.manifest.membership_epoch,
            placement_epoch: config.manifest.placement_epoch,
            max_blob_bytes: config.max_blob_bytes,
            timeout: config.timeout,
            next_stream_id: 1,
            next_sequence: 1,
            wire_transfer_attempts: 0,
            reconciliation: DurableReconciliationLedger::default(),
            records: Vec::new(),
            #[cfg(test)]
            next_fault: None,
        })
    }

    #[cfg(test)]
    pub fn arm_fault(&mut self, fault: PooledTransferFault) {
        self.next_fault = Some(fault);
    }

    #[must_use]
    pub const fn wire_transfer_attempts(&self) -> u64 {
        self.wire_transfer_attempts
    }

    #[must_use]
    pub fn records(&self) -> &[PooledTransferRecord] {
        &self.records
    }

    #[must_use]
    pub fn reconciliation(&self) -> &DurableReconciliationLedger {
        &self.reconciliation
    }

    /// Reconcile an unresolved `Uncertain` deficit against `target.target_peer`'s handle-rooted
    /// store.
    pub fn reconcile_uncertain_receiver(
        &mut self,
        target: PeerObjectTarget<'_>,
    ) -> crate::failures::Result<DurableReconciliationOutcome> {
        let binding = self.peers.get(target.target_peer).ok_or_else(|| {
            crate::failures::Failure::invalid_harness(format!(
                "unknown target peer for reconciliation: {}",
                target.target_peer
            ))
        })?;
        self.reconciliation.reconcile_against_store(target, &binding.store)
    }

    /// Execute one replication transfer action asynchronously over `/iroh-bytes/4`.
    pub async fn execute_action_async(
        &mut self,
        action: &molten_core::content_replication::Action,
    ) -> crate::failures::Result<TransferOutcome> {
        let source_peer_id = action
            .source_peer
            .as_deref()
            .ok_or_else(|| crate::failures::Failure::invalid_harness("live mesh transfer requires source_peer"))?;
        let manifest_ref =
            self.manifest_refs.get(&action.content_ref).cloned().ok_or_else(|| {
                crate::failures::Failure::invalid_harness("live mesh transfer lacks manifest binding")
            })?;

        // Refuse blind automatic retry whenever a prior Uncertain outcome is unreconciled.
        let target = PeerObjectTarget {
            target_peer: &action.target_peer,
            content_ref: &action.content_ref,
        };
        if let Some(hold) = self.reconciliation.get_hold(target) {
            return Ok(TransferOutcome::Uncertain(hold.evidence_ref.clone()));
        }
        let pending = self.allocate_pending_submission(&action.content_ref)?;
        #[cfg(test)]
        let active_fault = self.next_fault.take();
        #[cfg(not(test))]
        let active_fault: Option<()> = None;
        #[cfg(test)]
        let is_pre_dial_denied = matches!(active_fault, Some(PooledTransferFault::PreDialAdmissionDenied));
        #[cfg(not(test))]
        let is_pre_dial_denied = false;
        if is_pre_dial_denied
            || !self.peers.contains_key(source_peer_id)
            || !self.peers.contains_key(&action.target_peer)
        {
            return self.finish_pre_effect_denial(action, source_peer_id, pending);
        }
        let source_addr = self.peers[source_peer_id].endpoint_addr.clone();
        let target_store = std::sync::Arc::clone(&self.peers[&action.target_peer].store);
        let submitted = molten_core::fabric_transport::PendingFrameSubmission {
            progress: molten_core::fabric_transport::SubmissionProgress::Submitted,
            ..pending
        };
        self.wire_transfer_attempts = self.wire_transfer_attempts.saturating_add(1);
        debug_assert!(!manifest_ref.is_empty());
        debug_assert!(self.wire_transfer_attempts > 0);
        let fetch_result = crate::content_store_adapter::fetch_and_commit_durable_blob(
            crate::content_store_adapter::DurableBlobFetchInput {
                client: &self.client_endpoint,
                provider_addr: source_addr,
                expected_blob_ref: &action.content_ref,
                expected_len: Some(action.encoded_bytes),
                destination_store: &target_store,
                max_blob_bytes: self.max_blob_bytes,
                timeout: self.timeout,
            },
        )
        .await;
        let terminal_input = assemble_outcome_input(action, submitted, fetch_result, active_fault);
        self.finalize_transfer(action, source_peer_id, manifest_ref, terminal_input)
    }

    fn finalize_transfer(
        &mut self,
        action: &molten_core::content_replication::Action,
        source_peer_id: &str,
        manifest_ref: String,
        terminal_input: TransferTerminalInput,
    ) -> crate::failures::Result<TransferOutcome> {
        let classification = evaluate_pooled_transfer(&terminal_input);
        let subject = VerdictSubject {
            operation_id: &action.operation_id,
            content_ref: &action.content_ref,
            target_peer: &action.target_peer,
        };
        let evidence_ref = verdict_evidence_ref(subject, &classification);
        self.records.push(PooledTransferRecord {
            operation_id: action.operation_id.clone(),
            content_ref: action.content_ref.clone(),
            source_peer: source_peer_id.to_owned(),
            target_peer: action.target_peer.clone(),
            classification: classification.clone(),
            evidence_ref: evidence_ref.clone(),
        });
        debug_assert!(!evidence_ref.is_empty());
        debug_assert!(!self.records.is_empty());
        match classification.delivery_outcome {
            molten_core::fabric_transport::DeliveryOutcome::Delivered if classification.is_durable_repair_verified => {
                let commit_ref = terminal_input
                    .durable_commit_receipt
                    .as_ref()
                    .map_or_else(|| evidence_ref.clone(), |receipt| receipt.durable_commit_ref.clone());
                Ok(TransferOutcome::Received(build_verified_envelope(VerifiedEnvelopeInput {
                    action,
                    source_peer: source_peer_id,
                    manifest_ref,
                    transfer_ref: commit_ref,
                    transport_verification_ref: evidence_ref,
                    epochs: (self.generation, self.membership_epoch, self.placement_epoch),
                })))
            }
            molten_core::fabric_transport::DeliveryOutcome::NotDelivered
            | molten_core::fabric_transport::DeliveryOutcome::NotAttempted => {
                Ok(TransferOutcome::Unavailable(evidence_ref))
            }
            molten_core::fabric_transport::DeliveryOutcome::Uncertain
            | molten_core::fabric_transport::DeliveryOutcome::Pending
            | molten_core::fabric_transport::DeliveryOutcome::Delivered => {
                self.reconciliation.record_uncertain(UncertainDeficitHold {
                    operation_id: action.operation_id.clone(),
                    content_ref: action.content_ref.clone(),
                    target_peer: action.target_peer.clone(),
                    expected_bytes: action.encoded_bytes,
                    evidence_ref: evidence_ref.clone(),
                });
                Ok(TransferOutcome::Uncertain(evidence_ref))
            }
        }
    }

    fn allocate_pending_submission(
        &mut self,
        content_ref: &str,
    ) -> crate::failures::Result<molten_core::fabric_transport::PendingFrameSubmission> {
        let coord = SubmissionCoord {
            stream_id_raw: self.next_stream_id,
            sequence_raw: self.next_sequence,
        };
        let submission = make_pending_submission(coord, content_ref)?;
        let err = |msg| crate::failures::Failure::invalid_harness(msg);
        self.next_stream_id = self.next_stream_id.checked_add(1).ok_or_else(|| err("live mesh stream id overflow"))?;
        self.next_sequence = self.next_sequence.checked_add(1).ok_or_else(|| err("live mesh sequence overflow"))?;
        Ok(submission)
    }

    fn finish_pre_effect_denial(
        &mut self,
        action: &molten_core::content_replication::Action,
        source_peer_id: &str,
        pending: molten_core::fabric_transport::PendingFrameSubmission,
    ) -> crate::failures::Result<TransferOutcome> {
        let classification = evaluate_pooled_transfer(&TransferTerminalInput {
            pending,
            ack_observation: molten_core::fabric_transport::FrameAckObservation::ConnectionClosed,
            durable_commit_receipt: None,
            has_stream_interruption_after_receipt: false,
        });
        let evidence_ref = verdict_evidence_ref(
            VerdictSubject {
                operation_id: &action.operation_id,
                content_ref: &action.content_ref,
                target_peer: &action.target_peer,
            },
            &classification,
        );
        self.records.push(PooledTransferRecord {
            operation_id: action.operation_id.clone(),
            content_ref: action.content_ref.clone(),
            source_peer: source_peer_id.to_owned(),
            target_peer: action.target_peer.clone(),
            classification,
            evidence_ref: evidence_ref.clone(),
        });
        debug_assert!(!evidence_ref.is_empty());
        debug_assert!(!self.records.is_empty());
        Ok(TransferOutcome::Unavailable(evidence_ref))
    }
}

impl TransportPort for PooledTransferDriver {
    fn fetch(&mut self, action: &molten_core::content_replication::Action) -> crate::failures::Result<TransferOutcome> {
        let handle = self.runtime.clone();
        if tokio::runtime::Handle::try_current().is_ok() {
            tokio::task::block_in_place(|| handle.block_on(self.execute_action_async(action)))
        } else {
            handle.block_on(self.execute_action_async(action))
        }
    }
}
