use super::*;

impl TransferCoordinatorState {
    /// Pure read-only validation of an incoming chunk BEFORE attempting durable persistence.
    ///
    /// Does not mutate `committed` or `pending_assignments`, so a subsequent storage failure never
    /// leaves an unpersisted chunk falsely marked committed.
    pub fn validate_incoming_chunk(
        &self,
        chunk_ref: &str,
        observed_ref: &str,
        observed_bytes: u64,
    ) -> std::result::Result<(), TransferRejectionReason> {
        if crate::blocks::validate_blob_ref(chunk_ref).is_err() {
            return Err(TransferRejectionReason::InvalidChunkRef);
        }
        let Some(&expected_bytes) = self.expected.get(chunk_ref) else {
            return Err(TransferRejectionReason::UnexpectedChunk);
        };
        if self.already_present.contains(chunk_ref) || self.committed.contains(chunk_ref) {
            return Err(TransferRejectionReason::DuplicateAlreadyCommitted);
        }
        let Ok(max_bytes) = u64::try_from(self.config.max_chunk_bytes) else {
            return Err(TransferRejectionReason::OversizedChunk);
        };
        if observed_bytes == 0 || observed_bytes > max_bytes {
            return Err(TransferRejectionReason::OversizedChunk);
        }
        if observed_bytes != expected_bytes {
            return Err(TransferRejectionReason::LengthMismatch);
        }
        if observed_ref != chunk_ref {
            return Err(TransferRejectionReason::DigestMismatch);
        }
        Ok(())
    }

    /// Record a verified chunk as committed ONLY AFTER durable storage succeeded.
    pub fn mark_chunk_committed(&mut self, peer_id: &str, chunk_ref: &str) -> CoordinatorDecision {
        self.pending_assignments.remove(chunk_ref);
        self.committed.insert(chunk_ref.to_owned());
        CoordinatorDecision::CommitChunk {
            chunk_ref: chunk_ref.to_owned(),
            from_peer: peer_id.to_owned(),
        }
    }

    /// Record a rejected incoming chunk in the audit log.
    pub fn record_rejected_chunk(
        &mut self,
        peer_id: &str,
        chunk_ref: &str,
        reason: TransferRejectionReason,
    ) -> CoordinatorDecision {
        self.record_rejection(peer_id, chunk_ref, reason)
    }

    /// Pure transition evaluated when `peer_id` supplies a chunk claiming `chunk_ref` whose actual
    /// BLAKE3 digest is `observed_ref` and length is `observed_bytes`.
    pub fn on_chunk_received(
        &mut self,
        peer_id: &str,
        chunk_ref: &str,
        observed_ref: &str,
        observed_bytes: u64,
    ) -> CoordinatorDecision {
        match self.validate_incoming_chunk(chunk_ref, observed_ref, observed_bytes) {
            Ok(()) => self.mark_chunk_committed(peer_id, chunk_ref),
            Err(reason) => self.record_rejection(peer_id, chunk_ref, reason),
        }
    }

    /// Pure transition evaluated when `peer_id` fails to supply a valid `chunk_ref`: marks that
    /// peer failed for `chunk_ref` and fails over to the next healthy candidate peer if one exists.
    pub fn on_peer_failure(&mut self, peer_id: &str, chunk_ref: &str) -> CoordinatorDecision {
        self.failed_sources.entry(chunk_ref.to_owned()).or_default().insert(peer_id.to_owned());
        let failed = self.failed_sources.get(chunk_ref);
        let next_peer = self.peer_sources.get(chunk_ref).and_then(|peers| {
            peers.iter().find(|candidate| failed.is_none_or(|bad| !bad.contains(*candidate))).cloned()
        });
        match next_peer {
            Some(peer) => {
                self.pending_assignments.insert(chunk_ref.to_owned(), peer.clone());
                CoordinatorDecision::ReassignChunk {
                    chunk_ref: chunk_ref.to_owned(),
                    next_peer: peer,
                }
            }
            None => {
                self.pending_assignments.remove(chunk_ref);
                CoordinatorDecision::UnrecoverableChunk {
                    chunk_ref: chunk_ref.to_owned(),
                }
            }
        }
    }

    fn record_rejection(
        &mut self,
        peer_id: &str,
        chunk_ref: &str,
        reason: TransferRejectionReason,
    ) -> CoordinatorDecision {
        self.rejections.push(TransferRejection {
            peer_id: peer_id.to_owned(),
            chunk_ref: chunk_ref.to_owned(),
            reason,
        });
        CoordinatorDecision::RejectChunk {
            chunk_ref: chunk_ref.to_owned(),
            from_peer: peer_id.to_owned(),
            reason,
        }
    }
}
