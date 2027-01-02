/// Outcome returned by [`DedupeLedgerPort`] when admitting a replicated artifact delivery.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum DedupeDeliveryOutcome {
    First,
    Duplicate,
}

/// Target `(world_id, branch_id)` query for [`LinearizableHeadPort::observe_linearizable_head`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HeadQuery<'a> {
    pub world_id: &'a str,
    pub branch_id: &'a str,
}

/// Explicit effect port for observing the Raft-linearizable world head.
pub trait LinearizableHeadPort {
    /// Observe the current linearizable `CanonicalTipClaim` head for `query`.
    ///
    /// # Errors
    /// Fails closed if the Raft head cannot be observed or verified.
    fn observe_linearizable_head(
        &mut self,
        query: HeadQuery<'_>,
    ) -> Result<super::LinearizableHeadAnchor, super::ReplicationFailure>;
}

/// Explicit effect port for independently verifying Derive-the-World evidence proofs.
pub trait EvidenceProofPort {
    /// Verify one evidence proof artifact against the observed linearizable head anchor.
    ///
    /// # Errors
    /// Fails closed if the proof is malformed, unsigned, revoked, or bound to a different head.
    fn verify_evidence_proof(
        &mut self,
        anchor: &super::LinearizableHeadAnchor,
        proof: &super::ReplicatedArtifact,
    ) -> Result<(), super::ReplicationFailure>;
}

/// Explicit effect port for deduplicating replicated world-mesh deliveries.
pub trait DedupeLedgerPort {
    /// Record an artifact delivery against the deduplication ledger.
    ///
    /// # Errors
    /// Fails closed with [`ReplicationFailure::DedupeConflict`] if the same sequence/key is reused
    /// with conflicting payload or evidence.
    fn record_artifact_delivery(
        &mut self,
        anchor: &super::LinearizableHeadAnchor,
        artifact: &super::ReplicatedArtifact,
    ) -> Result<DedupeDeliveryOutcome, super::ReplicationFailure>;
}
