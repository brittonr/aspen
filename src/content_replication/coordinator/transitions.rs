use super::*;

impl TransferPlanTracker {
    /// Pure read-only validation of an incoming chunk BEFORE attempting durable persistence.
    ///
    /// Does not mutate `committed` or `pending_assignments`, so a subsequent storage failure never
    /// leaves an unpersisted chunk falsely marked committed.
    pub fn validate_incoming_chunk(
        &self,
        incoming: IncomingChunkSpec<'_>,
    ) -> std::result::Result<(), TransferRejectionReason> {
        if crate::blocks::validate_blob_ref(incoming.chunk_ref).is_err() {
            return Err(TransferRejectionReason::InvalidChunkRef);
        }
        let Some(&expected_bytes) = self.expected.get(incoming.chunk_ref) else {
            return Err(TransferRejectionReason::UnexpectedChunk);
        };
        if self.already_present.contains(incoming.chunk_ref) || self.committed.contains(incoming.chunk_ref) {
            return Err(TransferRejectionReason::DuplicateAlreadyCommitted);
        }
        let Ok(max_bytes) = u64::try_from(self.config.max_chunk_bytes) else {
            return Err(TransferRejectionReason::OversizedChunk);
        };
        if incoming.observed_bytes == 0 || incoming.observed_bytes > max_bytes {
            return Err(TransferRejectionReason::OversizedChunk);
        }
        if incoming.observed_bytes != expected_bytes {
            return Err(TransferRejectionReason::LengthMismatch);
        }
        if incoming.observed_ref != incoming.chunk_ref {
            return Err(TransferRejectionReason::DigestMismatch);
        }
        debug_assert_eq!(incoming.observed_bytes, expected_bytes);
        debug_assert_eq!(incoming.observed_ref, incoming.chunk_ref);
        Ok(())
    }

    /// Record a verified chunk as committed ONLY AFTER durable storage succeeded.
    pub fn mark_chunk_committed(&mut self, target: PeerChunkRef<'_>) -> TransferDecision {
        self.pending_assignments.remove(target.chunk_ref);
        self.committed.insert(target.chunk_ref.to_owned());
        TransferDecision::CommitChunk {
            chunk_ref: target.chunk_ref.to_owned(),
            from_peer: target.peer_id.to_owned(),
        }
    }

    /// Record a rejected incoming chunk in the audit log.
    pub fn record_rejected_chunk(
        &mut self,
        target: PeerChunkRef<'_>,
        reason: TransferRejectionReason,
    ) -> TransferDecision {
        self.record_rejection(target, reason)
    }

    /// Pure transition evaluated when `peer_id` supplies `incoming`.
    pub fn on_chunk_received(&mut self, peer_id: &str, incoming: IncomingChunkSpec<'_>) -> TransferDecision {
        let target = PeerChunkRef {
            peer_id,
            chunk_ref: incoming.chunk_ref,
        };
        match self.validate_incoming_chunk(incoming) {
            Ok(()) => self.mark_chunk_committed(target),
            Err(reason) => self.record_rejection(target, reason),
        }
    }

    /// Pure transition evaluated when `target.peer_id` fails to supply a valid `target.chunk_ref`:
    /// marks that peer failed and fails over to the next healthy candidate peer if one exists.
    pub fn on_peer_failure(&mut self, target: PeerChunkRef<'_>) -> TransferDecision {
        self.failed_sources
            .entry(target.chunk_ref.to_owned())
            .or_default()
            .insert(target.peer_id.to_owned());
        let failed = self.failed_sources.get(target.chunk_ref);
        let next_peer = self.peer_sources.get(target.chunk_ref).and_then(|peers| {
            peers.iter().find(|candidate| failed.is_none_or(|bad| !bad.contains(*candidate))).cloned()
        });
        debug_assert!(self.failed_sources.get(target.chunk_ref).is_some_and(|set| set.contains(target.peer_id)));
        debug_assert!(next_peer.as_deref() != Some(target.peer_id));
        match next_peer {
            Some(peer) => {
                self.pending_assignments.insert(target.chunk_ref.to_owned(), peer.clone());
                TransferDecision::ReassignChunk {
                    chunk_ref: target.chunk_ref.to_owned(),
                    next_peer: peer,
                }
            }
            None => {
                self.pending_assignments.remove(target.chunk_ref);
                TransferDecision::UnrecoverableChunk {
                    chunk_ref: target.chunk_ref.to_owned(),
                }
            }
        }
    }

    fn record_rejection(&mut self, target: PeerChunkRef<'_>, reason: TransferRejectionReason) -> TransferDecision {
        self.rejections.push(TransferRejection {
            peer_id: target.peer_id.to_owned(),
            chunk_ref: target.chunk_ref.to_owned(),
            reason,
        });
        TransferDecision::RejectChunk {
            chunk_ref: target.chunk_ref.to_owned(),
            from_peer: target.peer_id.to_owned(),
            reason,
        }
    }
}
